"""Task Management (G2-05 section 4): persons, task types, tasks, assignments, dependencies, recurrences, comments, the base flow.

The plan (5-13 step plan, TM-1) calls this revision ``0005_...``; 0005 was already taken by the workflow base flows, so it is 0006.

Revision ID: 0006
Revises: 0005
"""

from __future__ import annotations

import hashlib
import json
import uuid
from typing import Any

import sqlalchemy as sa
from alembic import op

revision = "0006"
down_revision = "0005"
branch_labels = None
depends_on = None

_NS = uuid.UUID("5d6c1a9e-3b7e-5c0a-9f55-0c0a0f4a7b01")  # the namespace of the 0001 seed ids
_SEED_ACTOR = "system:migration"
_COMMON = """
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    created_by  text        NOT NULL,
    updated_by  text        NOT NULL,
    row_version integer     NOT NULL DEFAULT 1 CHECK (row_version >= 1)
"""
_TASK_STATUSES = [
    ("waiting", 1, "planned"), ("ready", 2, "planned"), ("wip", 3, "active"), ("pending_review", 4, "active"),
    ("retake", 5, "active"), ("done", 6, "closed"), ("omitted", 7, "cancelled"),
]  # fmt: skip
_TASK_TYPES = [("general", 1), ("animation", 2), ("compositing", 3), ("sound", 4), ("editing", 5), ("grading", 6)]


def _id(*parts: str) -> str:
    return str(uuid.uuid5(_NS, "/".join(parts)))


def _digest(raw: Any) -> bytes:
    """The same bytes as ``workflow.definition.digest`` (kept here so an old migration never depends on later code)."""
    canonical = json.dumps(raw, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")
    return hashlib.sha256(b"cfa4-backlot-workflow/v1\x00" + canonical).digest()


def task_flow() -> dict[str, Any]:
    """The base flow ``task_default`` (G2-05 section 5): waiting, ready, wip, pending_review, done; retake; omitted."""
    approvers = ["owner", "producer", "coordinator"]
    no_open_subtasks = {"not": {"any": [{"has_children_in_state": {"category": c}} for c in ("planned", "active", "on_hold")]}}
    return {
        "schema": "cfa4.backlot.workflow/1", "target": {"kind": "task"},
        "states": [s for s, _, _ in _TASK_STATUSES], "initial": "waiting", "terminal": ["done", "omitted"],
        "transitions": [
            {"code": "make_ready", "command": "backlot.task.make_ready", "from": ["waiting"], "to": "ready"},
            {"code": "start", "command": "backlot.task.start", "from": ["waiting", "ready", "retake"], "to": "wip",
             "guard": {"predecessors_done": {}}},
            {"code": "submit", "command": "backlot.task.submit", "from": ["wip"], "to": "pending_review"},
            {"code": "approve", "command": "backlot.task.approve", "from": ["pending_review"], "to": "done", "roles": approvers,
             "guard": no_open_subtasks},
            {"code": "request_changes", "command": "backlot.task.request_changes", "from": ["pending_review"], "to": "retake",
             "roles": approvers, "comment_required": True},
            {"code": "omit", "command": "backlot.task.omit", "from": "*", "to": "omitted", "guard": no_open_subtasks},
        ],
    }  # fmt: skip


def upgrade() -> None:
    op.execute(
        f"""
        CREATE TABLE backlot.person (
            id uuid PRIMARY KEY,
            display_name text NOT NULL CHECK (display_name <> '' AND length(display_name) <= 200),
            anonymized_at timestamptz,
            os_user_ref text UNIQUE CHECK (os_user_ref IS NULL OR length(os_user_ref) <= 200),
            retired_at timestamptz,
            {_COMMON}
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.task_type (
            id uuid PRIMARY KEY,
            code text NOT NULL UNIQUE CHECK (code ~ '^[a-z][a-z0-9_]{{1,31}}$'),
            label_key text NOT NULL,
            applies_to_entity_type_id uuid REFERENCES backlot.entity_type(id),
            default_workflow_code text NOT NULL DEFAULT 'task_default' CHECK (default_workflow_code ~ '^[a-z][a-z0-9_]{{1,63}}$'),
            color text CHECK (color IS NULL OR color ~ '^#[0-9a-fA-F]{{6}}$'),
            ordinal smallint NOT NULL CHECK (ordinal >= 1),
            retired_at timestamptz,
            {_COMMON}
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.task_recurrence (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            template jsonb NOT NULL CHECK (jsonb_typeof(template) = 'object'),
            rrule text NOT NULL CHECK (rrule <> '' AND length(rrule) <= 500),
            dtstart date NOT NULL,
            until date,
            materialized_until date,
            active boolean NOT NULL DEFAULT true,
            {_COMMON},
            CONSTRAINT task_recurrence_range_check CHECK (until IS NULL OR until >= dtstart)
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.task (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            entity_id uuid REFERENCES backlot.production_entity(id) ON DELETE RESTRICT,
            parent_task_id uuid REFERENCES backlot.task(id) ON DELETE RESTRICT,
            task_type_id uuid NOT NULL REFERENCES backlot.task_type(id),
            title text NOT NULL CHECK (btrim(title) <> '' AND length(title) <= 500),
            description text CHECK (length(description) <= 20000),
            status_id uuid NOT NULL REFERENCES backlot.status(id),
            priority text NOT NULL DEFAULT 'normal' CHECK (priority IN ('low','normal','high','urgent')),
            estimate_minutes integer CHECK (estimate_minutes >= 0),
            start_date date,
            due_date date,
            actual_start_at timestamptz,
            actual_end_at timestamptz,
            recurrence_id uuid REFERENCES backlot.task_recurrence(id),
            occurrence_date date,
            retired_at timestamptz,
            {_COMMON},
            CONSTRAINT task_dates_check CHECK (due_date IS NULL OR start_date IS NULL OR due_date >= start_date),
            CONSTRAINT task_occurrence_key UNIQUE (recurrence_id, occurrence_date),
            CHECK ((recurrence_id IS NULL) = (occurrence_date IS NULL))
        )"""
    )
    op.execute("CREATE INDEX task_production_status_idx ON backlot.task (production_id, status_id)")
    op.execute("CREATE INDEX task_entity_idx ON backlot.task (entity_id)")
    op.execute("CREATE INDEX task_parent_idx ON backlot.task (parent_task_id)")
    op.execute("CREATE INDEX task_due_idx ON backlot.task (due_date) WHERE retired_at IS NULL")
    op.execute(
        """
        CREATE TABLE backlot.task_assignment (
            task_id uuid NOT NULL REFERENCES backlot.task(id),
            person_id uuid NOT NULL REFERENCES backlot.person(id),
            role text NOT NULL CHECK (role IN ('assignee','contributor','reviewer')),
            created_at timestamptz NOT NULL DEFAULT now(),
            created_by text NOT NULL,
            PRIMARY KEY (task_id, person_id, role)
        )"""
    )
    op.execute("CREATE INDEX task_assignment_person_idx ON backlot.task_assignment (person_id)")
    op.execute(
        """
        CREATE TABLE backlot.task_dependency (
            predecessor_id uuid NOT NULL REFERENCES backlot.task(id),
            successor_id uuid NOT NULL REFERENCES backlot.task(id),
            kind text NOT NULL CHECK (kind IN ('finish_to_start','start_to_start')),
            lag_days integer NOT NULL DEFAULT 0 CHECK (lag_days BETWEEN -3650 AND 3650),
            created_at timestamptz NOT NULL DEFAULT now(),
            created_by text NOT NULL,
            PRIMARY KEY (predecessor_id, successor_id),
            CHECK (predecessor_id <> successor_id)
        )"""
    )
    op.execute("CREATE INDEX task_dependency_successor_idx ON backlot.task_dependency (successor_id)")
    op.execute(
        f"""
        CREATE TABLE backlot.comment (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            subject_kind text NOT NULL CHECK (subject_kind ~ '^[a-z][a-z_]{{1,31}}$'),
            subject_id uuid NOT NULL,
            author_person_id uuid NOT NULL REFERENCES backlot.person(id),
            body text NOT NULL CHECK (btrim(body) <> '' AND length(body) <= 20000),
            reply_to_id uuid REFERENCES backlot.comment(id),
            transition_code text,
            edited_at timestamptz,
            retired_at timestamptz,
            {_COMMON}
        )"""
    )
    op.execute("CREATE INDEX comment_subject_idx ON backlot.comment (subject_kind, subject_id, created_at)")

    # --- database-enforced rules (G2-05 section 4); SQLSTATE BL2xx are mapped to error codes by the service layer
    op.execute(
        """
        CREATE FUNCTION backlot.check_task() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE e_prod uuid; e_type uuid; want uuid; p_prod uuid; r_prod uuid; up_n integer; down_n integer; cyc boolean;
        BEGIN
            IF NEW.entity_id IS NOT NULL THEN
                SELECT production_id, entity_type_id INTO e_prod, e_type FROM backlot.production_entity WHERE id = NEW.entity_id;
                IF e_prod IS DISTINCT FROM NEW.production_id THEN
                    RAISE EXCEPTION 'the element is in another production' USING ERRCODE = 'BL201';
                END IF;
            END IF;
            SELECT applies_to_entity_type_id INTO want FROM backlot.task_type WHERE id = NEW.task_type_id;
            IF want IS NOT NULL AND (NEW.entity_id IS NULL OR e_type IS DISTINCT FROM want) THEN
                RAISE EXCEPTION 'the task type does not apply to this element' USING ERRCODE = 'BL202';
            END IF;
            IF NEW.parent_task_id IS NOT NULL THEN
                SELECT production_id INTO p_prod FROM backlot.task WHERE id = NEW.parent_task_id;
                IF p_prod IS DISTINCT FROM NEW.production_id THEN
                    RAISE EXCEPTION 'the parent task is in another production' USING ERRCODE = 'BL201';
                END IF;
                WITH RECURSIVE up(id, parent, n) AS (
                    SELECT id, parent_task_id, 1 FROM backlot.task WHERE id = NEW.parent_task_id
                    UNION ALL
                    SELECT t.id, t.parent_task_id, up.n + 1 FROM backlot.task t JOIN up ON t.id = up.parent WHERE up.n < 20
                ) SELECT count(*), COALESCE(bool_or(id = NEW.id), false) INTO up_n, cyc FROM up;
                IF cyc THEN
                    RAISE EXCEPTION 'a task cannot be its own ancestor' USING ERRCODE = 'BL203';
                END IF;
                WITH RECURSIVE down(id, n) AS (
                    SELECT id, 1 FROM backlot.task WHERE parent_task_id = NEW.id
                    UNION ALL
                    SELECT t.id, d.n + 1 FROM backlot.task t JOIN down d ON t.parent_task_id = d.id WHERE d.n < 20
                ) SELECT COALESCE(max(n), 0) INTO down_n FROM down;
                IF up_n + 1 + down_n > 3 THEN
                    RAISE EXCEPTION 'subtasks go at most 3 levels deep' USING ERRCODE = 'BL203';
                END IF;
            END IF;
            IF NEW.recurrence_id IS NOT NULL THEN
                SELECT production_id INTO r_prod FROM backlot.task_recurrence WHERE id = NEW.recurrence_id;
                IF r_prod IS DISTINCT FROM NEW.production_id THEN
                    RAISE EXCEPTION 'the recurrence is in another production' USING ERRCODE = 'BL201';
                END IF;
            END IF;
            RETURN NEW;
        END $$"""
    )
    op.execute(
        "CREATE TRIGGER task_check BEFORE INSERT OR UPDATE OF production_id, entity_id, parent_task_id, task_type_id, recurrence_id "
        "ON backlot.task FOR EACH ROW EXECUTE FUNCTION backlot.check_task()"
    )
    op.execute(
        """
        CREATE FUNCTION backlot.check_task_dependency() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE p1 uuid; p2 uuid;
        BEGIN
            SELECT production_id INTO p1 FROM backlot.task WHERE id = NEW.predecessor_id;
            SELECT production_id INTO p2 FROM backlot.task WHERE id = NEW.successor_id;
            IF p1 IS DISTINCT FROM p2 THEN
                RAISE EXCEPTION 'the tasks are in different productions' USING ERRCODE = 'BL201';
            END IF;
            -- One writer at a time per production: two parallel inserts cannot close a cycle between them.
            PERFORM pg_advisory_xact_lock(hashtextextended('backlot.task_dependency:' || p1::text, 0));
            IF EXISTS (
                WITH RECURSIVE r(id) AS (
                    SELECT NEW.successor_id
                    UNION
                    SELECT d.successor_id FROM backlot.task_dependency d JOIN r ON d.predecessor_id = r.id
                ) SELECT 1 FROM r WHERE id = NEW.predecessor_id
            ) THEN
                RAISE EXCEPTION 'the dependency would close a cycle' USING ERRCODE = 'BL204';
            END IF;
            RETURN NEW;
        END $$"""
    )
    op.execute(
        "CREATE TRIGGER task_dependency_check BEFORE INSERT OR UPDATE OF predecessor_id, successor_id "
        "ON backlot.task_dependency FOR EACH ROW EXECUTE FUNCTION backlot.check_task_dependency()"
    )

    # --- seed: the task status list, the task types and the base flow
    list_id = _id("status_list", "task_default")
    op.execute(
        sa.text(
            "INSERT INTO backlot.status_list (id, code, target, created_by, updated_by) VALUES (CAST(:id AS uuid), 'task_default', 'task', :a, :a)"
        ).bindparams(id=list_id, a=_SEED_ACTOR)
    )
    for code, ordinal, category in _TASK_STATUSES:
        op.execute(
            sa.text(
                "INSERT INTO backlot.status (id, status_list_id, code, label_key, ordinal, category, created_by, updated_by) "
                "VALUES (CAST(:id AS uuid), CAST(:sl AS uuid), :code, :label, :ord, :cat, :a, :a)"
            ).bindparams(id=_id("status", "task_default", code), sl=list_id, code=code, label=f"status.task.{code}", ord=ordinal, cat=category, a=_SEED_ACTOR)
        )
    for code, ordinal in _TASK_TYPES:
        op.execute(
            sa.text(
                "INSERT INTO backlot.task_type (id, code, label_key, ordinal, created_by, updated_by) "
                "VALUES (CAST(:id AS uuid), :code, :label, :ord, :a, :a)"
            ).bindparams(id=_id("task_type", code), code=code, label=f"task_type.{code}", ord=ordinal, a=_SEED_ACTOR)
        )
    raw = task_flow()
    op.execute(
        sa.text(
            "INSERT INTO backlot.workflow_definition (id, code, version, production_id, target_kind, target_type_id, state, definition, "
            "digest, activated_at, created_by, updated_by) VALUES (CAST(:id AS uuid), 'task_default', 1, NULL, 'task', NULL, 'active', "
            "CAST(:d AS jsonb), :digest, now(), :a, :a)"
        ).bindparams(id=_id("workflow_definition", "task_default"), d=json.dumps(raw), digest=_digest(raw), a=_SEED_ACTOR)
    )


def downgrade() -> None:
    op.execute("ALTER TABLE backlot.workflow_definition DISABLE TRIGGER workflow_definition_guard")
    op.execute("DELETE FROM backlot.workflow_instance WHERE subject_kind = 'task'")
    op.execute("DELETE FROM backlot.workflow_state_period WHERE subject_kind = 'task'")
    op.execute("DELETE FROM backlot.workflow_definition WHERE target_kind = 'task'")
    op.execute("ALTER TABLE backlot.workflow_definition ENABLE TRIGGER workflow_definition_guard")
    for statement in (
        "DROP TABLE backlot.comment",
        "DROP TABLE backlot.task_dependency",
        "DROP TABLE backlot.task_assignment",
        "DROP TABLE backlot.task",
        "DROP TABLE backlot.task_recurrence",
        "DROP TABLE backlot.task_type",
        "DROP TABLE backlot.person",
        "DROP FUNCTION backlot.check_task_dependency()",
        "DROP FUNCTION backlot.check_task()",
        "DELETE FROM backlot.status WHERE status_list_id = CAST('" + _id("status_list", "task_default") + "' AS uuid)",
        "DELETE FROM backlot.status_list WHERE id = CAST('" + _id("status_list", "task_default") + "' AS uuid)",
    ):
        op.execute(statement)
