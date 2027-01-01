"""TimeTracker (16th step, G2-16 sections 4, 9): categories, the running timer, timesheets, time entries, the timesheet flow.

SPDX-License-Identifier: GPL-3.0-or-later

A time entry belongs to a *person* (not a resource); a timesheet is (production, person, ISO week). The rules that can live in the
database do: the minutes match the start and end, the entry sits on the timesheet of its person and week, a task of another
production or a retired task is refused, an approved timesheet takes only corrections and an open one only work rows. The view
``backlot.task_remaining_minutes`` of step 15 is redefined here: the estimate less the logged time (G2-16 section 9).

Revision ID: 0011
Revises: 0010
"""

from __future__ import annotations

import hashlib
import json
import uuid
from typing import Any

import sqlalchemy as sa
from alembic import op

revision = "0011"
down_revision = "0010"
branch_labels = None
depends_on = None

_NS = uuid.UUID("5d6c1a9e-3b7e-5c0a-9f55-0c0a0f4a7b01")  # the namespace of the 0001 seed ids
_SEED_ACTOR = "system:migration"
_OLD_KINDS = "'production','entity','task','version','document','delivery','archive','story'"
_NEW_KINDS = "'production','entity','task','version','document','delivery','archive','story','timesheet'"
_KIND_COLUMNS = (("workflow_definition", "target_kind"), ("workflow_instance", "subject_kind"), ("workflow_state_period", "subject_kind"))
_COMMON = """
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    created_by  text        NOT NULL,
    updated_by  text        NOT NULL,
    row_version integer     NOT NULL DEFAULT 1 CHECK (row_version >= 1)
"""
_LIST = "timesheet_default"
_STATUSES = [("open", 1, "planned"), ("submitted", 2, "active"), ("returned", 3, "active"), ("approved", 4, "closed")]
_CATEGORIES = [("creative", 1), ("retake", 2), ("meeting", 3), ("travel", 4), ("admin", 5), ("other", 6)]
_REQUIRES_TASK = {"creative", "retake"}


def _id(*parts: str) -> str:
    return str(uuid.uuid5(_NS, "/".join(parts)))


def _digest(raw: Any) -> bytes:
    """The same bytes as ``workflow.definition.digest`` (kept here so an old migration never depends on later code)."""
    canonical = json.dumps(raw, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")
    return hashlib.sha256(b"cfa4-backlot-workflow/v1\x00" + canonical).digest()


def timesheet_flow() -> dict[str, Any]:
    """The base flow ``timesheet_default`` (G2-16 section 4.3). The decisions of the approvers are ``human_only`` (R5.12)."""
    approvers = ["owner", "producer"]
    return {
        "schema": "cfa4.backlot.workflow/1", "target": {"kind": "timesheet"},
        "states": [s for s, _, _ in _STATUSES], "initial": "open", "terminal": ["approved"],
        "transitions": [
            {"code": "submit", "command": "backlot.timesheet.submit", "from": ["open", "returned"], "to": "submitted",
             "guard": {"all": [{"no_running_timer": {}}, {"has_entries": {}}]}},
            {"code": "return", "command": "backlot.timesheet.return", "from": ["submitted"], "to": "returned", "roles": approvers,
             "comment_required": True, "human_only": True},
            {"code": "approve", "command": "backlot.timesheet.approve", "from": ["submitted"], "to": "approved", "roles": approvers,
             "human_only": True},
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


_OLD_VIEW = """
    CREATE VIEW backlot.task_remaining_minutes AS
    SELECT t.id AS task_id, t.production_id,
           CASE WHEN o.is_open THEN coalesce(t.estimate_minutes, 0) ELSE 0 END AS remaining_minutes,
           (o.is_open AND t.estimate_minutes IS NULL) AS no_estimate
    FROM backlot.task t
    JOIN backlot.status s ON s.id = t.status_id
    CROSS JOIN LATERAL (SELECT t.retired_at IS NULL AND s.category NOT IN ('closed','cancelled') AS is_open) o"""

_NEW_VIEW = """
    CREATE VIEW backlot.task_remaining_minutes AS
    SELECT t.id AS task_id, t.production_id,
           CASE WHEN o.is_open THEN greatest(coalesce(t.estimate_minutes, 0) - l.logged, 0) ELSE 0 END AS remaining_minutes,
           (o.is_open AND t.estimate_minutes IS NULL) AS no_estimate,
           l.logged AS logged_minutes,
           (o.is_open AND t.estimate_minutes IS NOT NULL AND l.logged > t.estimate_minutes) AS over_estimate
    FROM backlot.task t
    JOIN backlot.status s ON s.id = t.status_id
    CROSS JOIN LATERAL (SELECT t.retired_at IS NULL AND s.category NOT IN ('closed','cancelled') AS is_open) o
    CROSS JOIN LATERAL (
        SELECT coalesce(sum(e.minutes), 0)::integer AS logged FROM backlot.time_entry e WHERE e.task_id = t.id AND e.retired_at IS NULL
    ) l"""


def upgrade() -> None:
    _set_kind_checks(_NEW_KINDS)
    op.execute(
        f"""
        CREATE TABLE backlot.time_category (
            id uuid PRIMARY KEY,
            production_id uuid REFERENCES backlot.production(id),
            code text NOT NULL CHECK (code ~ '^[a-z0-9][a-z0-9_-]{{0,63}}$'),
            label_key text NOT NULL CHECK (btrim(label_key) <> '' AND length(label_key) <= 200),
            name text CHECK (name IS NULL OR (btrim(name) <> '' AND length(name) <= 200)),
            requires_task boolean NOT NULL DEFAULT false,
            ordinal smallint NOT NULL,
            retired_at timestamptz,
            {_COMMON},
            CONSTRAINT time_category_code_key UNIQUE NULLS NOT DISTINCT (code, production_id)
        )"""
    )
    op.execute(
        """
        CREATE TABLE backlot.time_timer (
            person_id uuid PRIMARY KEY REFERENCES backlot.person(id),
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            task_id uuid REFERENCES backlot.task(id),
            category_id uuid NOT NULL REFERENCES backlot.time_category(id),
            note text CHECK (note IS NULL OR length(note) <= 2000),
            started_at timestamptz NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.timesheet (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            person_id uuid NOT NULL REFERENCES backlot.person(id),
            week_start date NOT NULL CHECK (extract(isodow FROM week_start) = 1),
            status_id uuid NOT NULL REFERENCES backlot.status(id),
            submitted_at timestamptz,
            decided_at timestamptz,
            {_COMMON},
            CONSTRAINT timesheet_key UNIQUE (production_id, person_id, week_start)
        )"""
    )
    op.execute("CREATE INDEX timesheet_status_idx ON backlot.timesheet (production_id, status_id)")
    op.execute(
        f"""
        CREATE TABLE backlot.time_entry (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            timesheet_id uuid NOT NULL REFERENCES backlot.timesheet(id),
            person_id uuid NOT NULL REFERENCES backlot.person(id),
            task_id uuid REFERENCES backlot.task(id),
            category_id uuid NOT NULL REFERENCES backlot.time_category(id),
            kind text NOT NULL DEFAULT 'work' CHECK (kind IN ('work','correction')),
            source text NOT NULL CHECK (source IN ('timer','manual')),
            work_date date NOT NULL,
            started_at timestamptz,
            ended_at timestamptz,
            minutes integer NOT NULL,
            note text CHECK (note IS NULL OR length(note) <= 2000),
            corrects_entry_id uuid REFERENCES backlot.time_entry(id),
            split_group_id uuid,
            retired_at timestamptz,
            {_COMMON},
            CONSTRAINT time_entry_span_check CHECK ((started_at IS NULL) = (ended_at IS NULL)),
            CONSTRAINT time_entry_order_check CHECK (ended_at IS NULL OR ended_at > started_at),
            CONSTRAINT time_entry_minutes_check
                CHECK (started_at IS NULL OR minutes = round(extract(epoch FROM (ended_at - started_at))::numeric / 60)),
            CONSTRAINT time_entry_rules_check CHECK (
                (kind = 'work' AND minutes BETWEEN 1 AND 1440 AND corrects_entry_id IS NULL)
                OR (kind = 'correction' AND minutes BETWEEN -1440 AND 1440 AND minutes <> 0 AND corrects_entry_id IS NOT NULL
                    AND started_at IS NULL AND note IS NOT NULL AND btrim(note) <> '')
            )
        )"""
    )
    op.execute("CREATE INDEX time_entry_person_idx ON backlot.time_entry (person_id, work_date) WHERE retired_at IS NULL")
    op.execute("CREATE INDEX time_entry_task_idx ON backlot.time_entry (task_id) WHERE retired_at IS NULL")
    op.execute("CREATE INDEX time_entry_production_idx ON backlot.time_entry (production_id, work_date) WHERE retired_at IS NULL")
    op.execute("CREATE INDEX time_entry_sheet_idx ON backlot.time_entry (timesheet_id)")

    # --- the rules of the database
    op.execute(
        """
        CREATE FUNCTION backlot.check_time_entry() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE s record; o record; tk record;
        BEGIN
            IF TG_OP = 'DELETE' THEN
                RAISE EXCEPTION 'a time entry is never deleted (a work row is retired, an approved one is corrected)' USING ERRCODE = 'BL403';
            END IF;
            IF TG_OP = 'UPDATE' AND OLD.kind = 'correction' THEN
                RAISE EXCEPTION 'a correction never changes' USING ERRCODE = 'BL404';
            END IF;
            SELECT ts.production_id, ts.person_id, ts.week_start, st.code AS status_code INTO s
              FROM backlot.timesheet ts JOIN backlot.status st ON st.id = ts.status_id WHERE ts.id = NEW.timesheet_id;
            IF NOT FOUND OR s.production_id <> NEW.production_id OR s.person_id <> NEW.person_id THEN
                RAISE EXCEPTION 'the entry is not on a timesheet of its production and person' USING ERRCODE = 'BL401';
            END IF;
            IF date_trunc('week', NEW.work_date::timestamp)::date <> s.week_start THEN
                RAISE EXCEPTION 'the entry date is not in the week of its timesheet' USING ERRCODE = 'BL401';
            END IF;
            IF NEW.task_id IS NOT NULL THEN
                SELECT production_id, retired_at INTO tk FROM backlot.task WHERE id = NEW.task_id;
                IF tk.production_id <> NEW.production_id THEN
                    RAISE EXCEPTION 'the task is in another production' USING ERRCODE = 'BL401';
                END IF;
                IF tk.retired_at IS NOT NULL AND NEW.retired_at IS NULL AND (TG_OP = 'INSERT' OR OLD.task_id IS DISTINCT FROM NEW.task_id) THEN
                    RAISE EXCEPTION 'the task is retired' USING ERRCODE = 'BL402';
                END IF;
            END IF;
            IF NEW.kind = 'work' THEN
                IF s.status_code NOT IN ('open', 'returned') THEN
                    RAISE EXCEPTION 'the timesheet is not open for changes' USING ERRCODE = 'BL403';
                END IF;
                IF TG_OP = 'UPDATE' AND OLD.timesheet_id <> NEW.timesheet_id AND NOT EXISTS (
                    SELECT 1 FROM backlot.timesheet ts JOIN backlot.status st ON st.id = ts.status_id
                    WHERE ts.id = OLD.timesheet_id AND st.code IN ('open', 'returned')) THEN
                    RAISE EXCEPTION 'the timesheet of the entry is not open for changes' USING ERRCODE = 'BL403';
                END IF;
            ELSE
                IF s.status_code <> 'approved' THEN
                    RAISE EXCEPTION 'a correction goes on an approved timesheet' USING ERRCODE = 'BL404';
                END IF;
                SELECT * INTO o FROM backlot.time_entry WHERE id = NEW.corrects_entry_id;
                IF NOT FOUND OR o.kind <> 'work' OR o.timesheet_id <> NEW.timesheet_id OR o.person_id <> NEW.person_id
                   OR o.production_id <> NEW.production_id THEN
                    RAISE EXCEPTION 'a correction names a work entry of the same timesheet' USING ERRCODE = 'BL404';
                END IF;
            END IF;
            RETURN NEW;
        END $$"""
    )
    op.execute(
        "CREATE TRIGGER time_entry_check BEFORE INSERT OR UPDATE OR DELETE ON backlot.time_entry "
        "FOR EACH ROW EXECUTE FUNCTION backlot.check_time_entry()"
    )
    op.execute(
        "CREATE TRIGGER timesheet_status_check BEFORE INSERT OR UPDATE OF status_id ON backlot.timesheet "
        f"FOR EACH ROW EXECUTE FUNCTION backlot.check_story_status('{_LIST}')"
    )

    # --- the remaining work of step 15, now less the logged time (G2-16 section 9)
    op.execute("DROP VIEW backlot.task_remaining_minutes")
    op.execute(_NEW_VIEW)

    # --- seed: the base categories, the status list and the base flow
    for code, ordinal in _CATEGORIES:
        op.execute(
            sa.text(
                "INSERT INTO backlot.time_category (id, production_id, code, label_key, requires_task, ordinal, created_by, updated_by) "
                "VALUES (CAST(:id AS uuid), NULL, :code, :label, :req, :ord, :a, :a)"
            ).bindparams(id=_id("time_category", code), code=code, label=f"time.category.{code}", req=code in _REQUIRES_TASK, ord=ordinal, a=_SEED_ACTOR)
        )
    list_id = _id("status_list", _LIST)
    op.execute(
        sa.text(
            "INSERT INTO backlot.status_list (id, code, target, created_by, updated_by) VALUES (CAST(:id AS uuid), :code, 'timesheet', :a, :a)"
        ).bindparams(id=list_id, code=_LIST, a=_SEED_ACTOR)
    )
    for code, ordinal, category in _STATUSES:
        op.execute(
            sa.text(
                "INSERT INTO backlot.status (id, status_list_id, code, label_key, ordinal, category, created_by, updated_by) "
                "VALUES (CAST(:id AS uuid), CAST(:sl AS uuid), :code, :label, :ord, :cat, :a, :a)"
            ).bindparams(id=_id("status", _LIST, code), sl=list_id, code=code, label=f"status.timesheet.{code}", ord=ordinal, cat=category, a=_SEED_ACTOR)
        )
    raw = timesheet_flow()
    op.execute(
        sa.text(
            "INSERT INTO backlot.workflow_definition (id, code, version, production_id, target_kind, target_type_id, state, definition, "
            "digest, activated_at, created_by, updated_by) VALUES (CAST(:id AS uuid), :code, 1, NULL, 'timesheet', NULL, 'active', "
            "CAST(:d AS jsonb), :digest, now(), :a, :a)"
        ).bindparams(id=_id("workflow_definition", _LIST), code=_LIST, d=json.dumps(raw), digest=_digest(raw), a=_SEED_ACTOR)
    )


def downgrade() -> None:
    op.execute("ALTER TABLE backlot.workflow_definition DISABLE TRIGGER workflow_definition_guard")
    op.execute("DELETE FROM backlot.workflow_instance WHERE subject_kind = 'timesheet'")
    op.execute("DELETE FROM backlot.workflow_state_period WHERE subject_kind = 'timesheet'")
    op.execute("DELETE FROM backlot.workflow_definition WHERE target_kind = 'timesheet'")
    op.execute("ALTER TABLE backlot.workflow_definition ENABLE TRIGGER workflow_definition_guard")
    op.execute("DROP VIEW backlot.task_remaining_minutes")
    op.execute(_OLD_VIEW)
    op.execute("ALTER TABLE backlot.time_entry DISABLE TRIGGER time_entry_check")
    for statement in (
        "DROP TABLE backlot.time_entry",
        "DROP TABLE backlot.timesheet",
        "DROP TABLE backlot.time_timer",
        "DROP TABLE backlot.time_category",
        "DROP FUNCTION backlot.check_time_entry()",
    ):
        op.execute(statement)
    list_id = _id("status_list", _LIST)
    op.execute(f"DELETE FROM backlot.status WHERE status_list_id = CAST('{list_id}' AS uuid)")
    op.execute(f"DELETE FROM backlot.status_list WHERE id = CAST('{list_id}' AS uuid)")
    _set_kind_checks(_OLD_KINDS)
