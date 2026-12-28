"""Rundown & Story (27th step, RS-G2 sections 3 and 4): stories and their versions, rundowns, blocks, items, links, the story flow.

SPDX-License-Identifier: GPL-3.0-or-later

Times are ``bigint`` ticks (254 016 000 000 per second), never floats (R5.10). The ``story`` workflow target is added to the
three kind lists of migration 0004; the base flow ``story_default`` is seeded with the approval transitions ``human_only`` (R5.12).

Revision ID: 0009
Revises: 0008
"""

from __future__ import annotations

import hashlib
import json
import uuid
from typing import Any

import sqlalchemy as sa
from alembic import op

revision = "0009"
down_revision = "0008"
branch_labels = None
depends_on = None

_NS = uuid.UUID("5d6c1a9e-3b7e-5c0a-9f55-0c0a0f4a7b01")  # the namespace of the 0001 seed ids
_SEED_ACTOR = "system:migration"
_OLD_KINDS = "'production','entity','task','version','document','delivery','archive'"
_NEW_KINDS = "'production','entity','task','version','document','delivery','archive','story'"
_KIND_COLUMNS = (("workflow_definition", "target_kind"), ("workflow_instance", "subject_kind"), ("workflow_state_period", "subject_kind"))
_COMMON = """
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    created_by  text        NOT NULL,
    updated_by  text        NOT NULL,
    row_version integer     NOT NULL DEFAULT 1 CHECK (row_version >= 1)
"""
_STORY_STATUSES = [
    ("planned", 1, "planned"), ("ingesting", 2, "active"), ("editing", 3, "active"), ("review", 4, "active"),
    ("approved", 5, "active"), ("delivered", 6, "closed"),
]  # fmt: skip
_RUNDOWN_STATUSES = [("planned", 1, "planned"), ("on_air_ready", 2, "active"), ("done", 3, "closed")]
_STORY_LIST, _RUNDOWN_LIST = "story_default", "rundown_default"
_TICK_MAX = 2**63 - 1


def _id(*parts: str) -> str:
    return str(uuid.uuid5(_NS, "/".join(parts)))


def _digest(raw: Any) -> bytes:
    """The same bytes as ``workflow.definition.digest`` (kept here so an old migration never depends on later code)."""
    canonical = json.dumps(raw, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")
    return hashlib.sha256(b"cfa4-backlot-workflow/v1\x00" + canonical).digest()


def story_flow() -> dict[str, Any]:
    """The base flow ``story_default`` (RS-G2 section 4): planned, ingesting, editing, review, approved, delivered."""
    approvers = ["owner", "producer", "coordinator"]
    return {
        "schema": "cfa4.backlot.workflow/1", "target": {"kind": "story"},
        "states": [s for s, _, _ in _STORY_STATUSES], "initial": "planned", "terminal": ["delivered"],
        "transitions": [
            {"code": "start_ingest", "command": "backlot.story.start_ingest", "from": ["planned"], "to": "ingesting"},
            {"code": "start_edit", "command": "backlot.story.start_edit", "from": ["planned", "ingesting"], "to": "editing"},
            {"code": "submit_review", "command": "backlot.story.submit_review", "from": ["editing"], "to": "review"},
            {"code": "approve", "command": "backlot.story.approve", "from": ["review"], "to": "approved", "roles": approvers,
             "human_only": True},
            {"code": "request_changes", "command": "backlot.story.request_changes", "from": ["review"], "to": "editing",
             "roles": approvers, "comment_required": True, "human_only": True},
            {"code": "deliver", "command": "backlot.story.deliver", "from": ["approved"], "to": "delivered", "roles": approvers},
        ],
    }  # fmt: skip


def _set_kind_checks(kinds: str) -> None:
    conn = op.get_bind()
    for table, column in _KIND_COLUMNS:
        found = conn.execute(
            sa.text(
                "SELECT conname FROM pg_constraint WHERE conrelid = CAST(:t AS regclass) AND contype = 'c' "
                "AND pg_get_constraintdef(oid) LIKE :pat"
            ),
            {"t": f"backlot.{table}", "pat": f"%{column} = ANY%"},
        ).scalars().all()
        for name in found:
            op.execute(f'ALTER TABLE backlot.{table} DROP CONSTRAINT "{name}"')
        op.execute(f"ALTER TABLE backlot.{table} ADD CONSTRAINT {table}_{column}_check CHECK ({column} IN ({kinds}))")


def _vector(columns: tuple[tuple[str, str, str], ...]) -> str:
    parts: list[str] = []
    for column, weight, kind in columns:
        configs = ("backlot.backlot_fold",) if kind == "c" else ("backlot.backlot_hu", "backlot.backlot_en", "backlot.backlot_fold")
        for config in configs:
            parts.append(f"setweight(to_tsvector('{config}'::regconfig, coalesce({column}, '')), '{weight}')")
    return " || ".join(parts)


_VECTORS: dict[str, tuple[tuple[str, str, str], ...]] = {
    "story": (("code", "A", "c"), ("title", "B", "t"), ("summary", "C", "t")),
    "rundown": (("code", "A", "c"), ("title", "B", "t")),
}


def upgrade() -> None:
    _set_kind_checks(_NEW_KINDS)
    op.execute(
        f"""
        CREATE TABLE backlot.story (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            code text NOT NULL CHECK (code ~ '^[A-Za-z0-9][A-Za-z0-9_.-]{{0,63}}$'),
            title text NOT NULL CHECK (btrim(title) <> '' AND length(title) <= 300),
            summary text CHECK (length(summary) <= 20000),
            owner_person_id uuid REFERENCES backlot.person(id),
            status_id uuid NOT NULL REFERENCES backlot.status(id),
            planned_duration_tick bigint CHECK (planned_duration_tick >= 0),
            script_ref jsonb CHECK (script_ref IS NULL OR (jsonb_typeof(script_ref) = 'object' AND length(script_ref::text) <= 4000)),
            archived_at timestamptz,
            current_version integer NOT NULL DEFAULT 1 CHECK (current_version >= 1),
            {_COMMON},
            CONSTRAINT story_code_key UNIQUE (production_id, code)
        )"""
    )
    op.execute("CREATE INDEX story_status_idx ON backlot.story (production_id, status_id)")
    op.execute(
        """
        CREATE TABLE backlot.story_version (
            story_id uuid NOT NULL REFERENCES backlot.story(id),
            version integer NOT NULL CHECK (version >= 1),
            snapshot jsonb NOT NULL CHECK (jsonb_typeof(snapshot) = 'object' AND octet_length(snapshot::text) <= 1048576),
            note text CHECK (length(note) <= 2000),
            created_at timestamptz NOT NULL DEFAULT now(),
            created_by text NOT NULL,
            PRIMARY KEY (story_id, version)
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.rundown (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            code text NOT NULL CHECK (code ~ '^[A-Za-z0-9][A-Za-z0-9_.-]{{0,63}}$'),
            title text NOT NULL CHECK (btrim(title) <> '' AND length(title) <= 300),
            air_ref text CHECK (length(air_ref) <= 200),
            planned_start timestamptz,
            status_id uuid NOT NULL REFERENCES backlot.status(id),
            archived_at timestamptz,
            {_COMMON},
            CONSTRAINT rundown_code_key UNIQUE (production_id, code)
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.rundown_block (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            rundown_id uuid NOT NULL REFERENCES backlot.rundown(id),
            position integer CHECK (position >= 0),
            title text NOT NULL CHECK (btrim(title) <> '' AND length(title) <= 300),
            deleted_at timestamptz,
            {_COMMON},
            CHECK ((deleted_at IS NULL) = (position IS NOT NULL)),
            CONSTRAINT rundown_block_position_key UNIQUE (rundown_id, position) DEFERRABLE INITIALLY DEFERRED
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.rundown_item (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            rundown_id uuid NOT NULL REFERENCES backlot.rundown(id),
            block_id uuid NOT NULL REFERENCES backlot.rundown_block(id),
            story_id uuid NOT NULL REFERENCES backlot.story(id),
            position integer CHECK (position >= 0),
            planned_duration_tick bigint NOT NULL CHECK (planned_duration_tick >= 0),
            actual_duration_tick bigint CHECK (actual_duration_tick >= 0),
            note text CHECK (length(note) <= 4000),
            deleted_at timestamptz,
            {_COMMON},
            CHECK ((deleted_at IS NULL) = (position IS NOT NULL)),
            CONSTRAINT rundown_item_position_key UNIQUE (block_id, position) DEFERRABLE INITIALLY DEFERRED
        )"""
    )
    op.execute("CREATE INDEX rundown_item_rundown_idx ON backlot.rundown_item (rundown_id)")
    op.execute("CREATE INDEX rundown_item_story_idx ON backlot.rundown_item (story_id)")
    op.execute(
        f"""
        CREATE TABLE backlot.story_link (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            story_id uuid NOT NULL REFERENCES backlot.story(id),
            kind text NOT NULL CHECK (kind IN ('structure_entity','media_item','edit_project','qc_report','delivery_package')),
            ref_id text NOT NULL CHECK (btrim(ref_id) <> '' AND length(ref_id) <= 500),
            ref_sha256 bytea,
            deleted_at timestamptz,
            {_COMMON},
            CHECK ((kind = 'qc_report') = (ref_sha256 IS NOT NULL)),
            CHECK (ref_sha256 IS NULL OR octet_length(ref_sha256) = 32)
        )"""
    )
    op.execute("CREATE UNIQUE INDEX story_link_key ON backlot.story_link (story_id, kind, ref_id) WHERE deleted_at IS NULL")
    op.execute("CREATE INDEX story_link_ref ON backlot.story_link (kind, ref_id)")

    # --- database-enforced rules; SQLSTATE BL3xx are mapped to error codes by the service layer
    op.execute(
        """
        CREATE FUNCTION backlot.check_rundown_rows() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE r_prod uuid; s_prod uuid; b_run uuid;
        BEGIN
            IF TG_TABLE_NAME = 'story_link' THEN
                SELECT production_id INTO s_prod FROM backlot.story WHERE id = NEW.story_id;
                IF s_prod IS DISTINCT FROM NEW.production_id THEN
                    RAISE EXCEPTION 'the story is in another production' USING ERRCODE = 'BL301';
                END IF;
                RETURN NEW;
            END IF;
            SELECT production_id INTO r_prod FROM backlot.rundown WHERE id = NEW.rundown_id;
            IF r_prod IS DISTINCT FROM NEW.production_id THEN
                RAISE EXCEPTION 'the rundown is in another production' USING ERRCODE = 'BL301';
            END IF;
            IF TG_TABLE_NAME = 'rundown_item' THEN
                SELECT production_id INTO s_prod FROM backlot.story WHERE id = NEW.story_id;
                IF s_prod IS DISTINCT FROM NEW.production_id THEN
                    RAISE EXCEPTION 'the story is in another production' USING ERRCODE = 'BL301';
                END IF;
                SELECT rundown_id INTO b_run FROM backlot.rundown_block WHERE id = NEW.block_id;
                IF b_run IS DISTINCT FROM NEW.rundown_id THEN
                    RAISE EXCEPTION 'the block belongs to another rundown' USING ERRCODE = 'BL302';
                END IF;
            END IF;
            RETURN NEW;
        END $$"""
    )
    op.execute(
        "CREATE TRIGGER rundown_block_check BEFORE INSERT OR UPDATE OF production_id, rundown_id ON backlot.rundown_block "
        "FOR EACH ROW EXECUTE FUNCTION backlot.check_rundown_rows()"
    )
    op.execute(
        "CREATE TRIGGER rundown_item_check BEFORE INSERT OR UPDATE OF production_id, rundown_id, block_id, story_id ON backlot.rundown_item "
        "FOR EACH ROW EXECUTE FUNCTION backlot.check_rundown_rows()"
    )
    op.execute(
        "CREATE TRIGGER story_link_check BEFORE INSERT OR UPDATE OF production_id, story_id ON backlot.story_link "
        "FOR EACH ROW EXECUTE FUNCTION backlot.check_rundown_rows()"
    )
    op.execute(
        """
        CREATE FUNCTION backlot.check_story_status() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE list_code text;
        BEGIN
            SELECT sl.code INTO list_code FROM backlot.status s JOIN backlot.status_list sl ON sl.id = s.status_list_id WHERE s.id = NEW.status_id;
            IF list_code IS DISTINCT FROM TG_ARGV[0] THEN
                RAISE EXCEPTION 'the status is not in the % status list', TG_ARGV[0] USING ERRCODE = 'BL303';
            END IF;
            RETURN NEW;
        END $$"""
    )
    op.execute(
        "CREATE TRIGGER story_status_check BEFORE INSERT OR UPDATE OF status_id ON backlot.story "
        f"FOR EACH ROW EXECUTE FUNCTION backlot.check_story_status('{_STORY_LIST}')"
    )
    op.execute(
        "CREATE TRIGGER rundown_status_check BEFORE INSERT OR UPDATE OF status_id ON backlot.rundown "
        f"FOR EACH ROW EXECUTE FUNCTION backlot.check_story_status('{_RUNDOWN_LIST}')"
    )
    op.execute(
        """
        CREATE FUNCTION backlot.story_version_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            RAISE EXCEPTION 'a story version is a snapshot and never changes' USING ERRCODE = 'BL304';
        END $$"""
    )
    op.execute(
        "CREATE TRIGGER story_version_guard BEFORE UPDATE OR DELETE ON backlot.story_version "
        "FOR EACH ROW EXECUTE FUNCTION backlot.story_version_immutable()"
    )

    # --- search vectors (the same construction as migration 0008)
    for table, columns in _VECTORS.items():
        op.execute(f"ALTER TABLE backlot.{table} ADD COLUMN search_vector tsvector GENERATED ALWAYS AS ({_vector(columns)}) STORED")
        op.execute(f"CREATE INDEX {table}_search_idx ON backlot.{table} USING gin (search_vector)")
    op.execute("CREATE INDEX story_title_trgm_idx ON backlot.story USING gin (backlot.f_norm(title) gin_trgm_ops)")
    op.execute("CREATE INDEX story_code_trgm_idx ON backlot.story USING gin (backlot.f_norm(code) gin_trgm_ops)")
    op.execute("CREATE INDEX rundown_title_trgm_idx ON backlot.rundown USING gin (backlot.f_norm(title) gin_trgm_ops)")
    op.execute("CREATE INDEX rundown_code_trgm_idx ON backlot.rundown USING gin (backlot.f_norm(code) gin_trgm_ops)")

    # --- seed: the two status lists and the base flow of the story
    for list_code, target, statuses, prefix in (
        (_STORY_LIST, "story", _STORY_STATUSES, "story"), (_RUNDOWN_LIST, "rundown", _RUNDOWN_STATUSES, "rundown"),
    ):
        list_id = _id("status_list", list_code)
        op.execute(
            sa.text(
                "INSERT INTO backlot.status_list (id, code, target, created_by, updated_by) VALUES (CAST(:id AS uuid), :code, :t, :a, :a)"
            ).bindparams(id=list_id, code=list_code, t=target, a=_SEED_ACTOR)
        )
        for code, ordinal, category in statuses:
            op.execute(
                sa.text(
                    "INSERT INTO backlot.status (id, status_list_id, code, label_key, ordinal, category, created_by, updated_by) "
                    "VALUES (CAST(:id AS uuid), CAST(:sl AS uuid), :code, :label, :ord, :cat, :a, :a)"
                ).bindparams(id=_id("status", list_code, code), sl=list_id, code=code, label=f"status.{prefix}.{code}", ord=ordinal, cat=category, a=_SEED_ACTOR)
            )
    raw = story_flow()
    op.execute(
        sa.text(
            "INSERT INTO backlot.workflow_definition (id, code, version, production_id, target_kind, target_type_id, state, definition, "
            "digest, activated_at, created_by, updated_by) VALUES (CAST(:id AS uuid), :code, 1, NULL, 'story', NULL, 'active', "
            "CAST(:d AS jsonb), :digest, now(), :a, :a)"
        ).bindparams(id=_id("workflow_definition", _STORY_LIST), code=_STORY_LIST, d=json.dumps(raw), digest=_digest(raw), a=_SEED_ACTOR)
    )


def downgrade() -> None:
    op.execute("ALTER TABLE backlot.workflow_definition DISABLE TRIGGER workflow_definition_guard")
    op.execute("DELETE FROM backlot.workflow_instance WHERE subject_kind = 'story'")
    op.execute("DELETE FROM backlot.workflow_state_period WHERE subject_kind = 'story'")
    op.execute("DELETE FROM backlot.workflow_definition WHERE target_kind = 'story'")
    op.execute("ALTER TABLE backlot.workflow_definition ENABLE TRIGGER workflow_definition_guard")
    op.execute("ALTER TABLE backlot.story_version DISABLE TRIGGER story_version_guard")
    for statement in (
        "DROP TABLE backlot.story_link",
        "DROP TABLE backlot.rundown_item",
        "DROP TABLE backlot.rundown_block",
        "DROP TABLE backlot.rundown",
        "DROP TABLE backlot.story_version",
        "DROP TABLE backlot.story",
        "DROP FUNCTION backlot.story_version_immutable()",
        "DROP FUNCTION backlot.check_story_status()",
        "DROP FUNCTION backlot.check_rundown_rows()",
    ):
        op.execute(statement)
    for list_code in (_STORY_LIST, _RUNDOWN_LIST):
        list_id = _id("status_list", list_code)
        op.execute(f"DELETE FROM backlot.status WHERE status_list_id = CAST('{list_id}' AS uuid)")
        op.execute(f"DELETE FROM backlot.status_list WHERE id = CAST('{list_id}' AS uuid)")
    _set_kind_checks(_OLD_KINDS)
