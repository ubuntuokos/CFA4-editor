"""Resource Planning, preparation (G2-15 sections 2.1, 2.3, 3.1, 4.1): resources, teams, work calendars, exceptions, the day capacity.

Prepared outside the gate (5-13 step plan, backlothub.md chapter 4): only the schema and the rules that live in the database.
No event, no scenario, no Gantt, no holiday generation (the ``holidays`` package is still to be checked at G3).

Revision ID: 0010
Revises: 0009
"""

from __future__ import annotations

import uuid

import sqlalchemy as sa
from alembic import op

revision = "0010"
down_revision = "0009"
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


def upgrade() -> None:
    op.execute(
        f"""
        CREATE TABLE backlot.work_calendar (
            id uuid PRIMARY KEY,
            code text NOT NULL UNIQUE CHECK (code ~ '^[a-z0-9][a-z0-9_-]{{1,63}}$'),
            name text NOT NULL CHECK (btrim(name) <> '' AND length(name) <= 200),
            country char(2) CHECK (country IS NULL OR country ~ '^[A-Z]{{2}}$'),
            weekly_minutes smallint[] NOT NULL CHECK (
                array_length(weekly_minutes, 1) = 7 AND array_position(weekly_minutes, NULL) IS NULL
                AND 0 <= ALL (weekly_minutes) AND 1440 >= ALL (weekly_minutes)),
            {_COMMON}
        )"""
    )
    # the system calendar of last resort: Monday to Friday, 8 hours, no holidays (G2-15 2.3)
    op.execute(
        sa.text(
            "INSERT INTO backlot.work_calendar (id, code, name, weekly_minutes, created_by, updated_by) "
            "VALUES (CAST(:id AS uuid), 'default', 'Default (Mon-Fri, 8 h)', '{480,480,480,480,480,0,0}', :a, :a)"
        ).bindparams(id=str(uuid.uuid5(_NS, "work_calendar/default")), a=_SEED_ACTOR)
    )
    # G2-15 2.3 puts this on ``production`` as a column; a side table instead keeps the merged production table (and the code that reads
    # it at older revisions) untouched, and is the same one-per-production fact.
    op.execute(
        """
        CREATE TABLE backlot.production_work_calendar (
            production_id uuid PRIMARY KEY REFERENCES backlot.production(id),
            calendar_id uuid NOT NULL REFERENCES backlot.work_calendar(id),
            updated_at timestamptz NOT NULL DEFAULT now(),
            updated_by text NOT NULL
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.resource (
            id uuid PRIMARY KEY,
            kind text NOT NULL DEFAULT 'person' CHECK (kind IN ('person')),
            person_id uuid NOT NULL UNIQUE REFERENCES backlot.person(id) ON DELETE RESTRICT,
            roles text[] NOT NULL DEFAULT '{{}}' CHECK (cardinality(roles) <= 20 AND array_position(roles, NULL) IS NULL),  -- the texts: the service
            note text CHECK (length(note) <= 2000),
            retired_at timestamptz,
            {_COMMON}
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.team (
            id uuid PRIMARY KEY,
            code text NOT NULL CHECK (code ~ '^[a-z0-9][a-z0-9_-]{{1,63}}$'),
            name text NOT NULL CHECK (btrim(name) <> '' AND length(name) <= 200),
            label_key text,
            kind text NOT NULL CHECK (kind IN ('department','team')),
            production_id uuid REFERENCES backlot.production(id),
            retired_at timestamptz,
            {_COMMON}
        )"""
    )
    # (code, production) is unique, and NULL (a team of no production) counts as one value
    op.execute("CREATE UNIQUE INDEX team_code_key ON backlot.team (code, coalesce(production_id, '00000000-0000-0000-0000-000000000000'::uuid))")
    op.execute(
        """
        CREATE TABLE backlot.team_member (
            team_id uuid NOT NULL REFERENCES backlot.team(id),
            resource_id uuid NOT NULL REFERENCES backlot.resource(id),
            valid_from date NOT NULL,
            valid_until date,
            created_at timestamptz NOT NULL DEFAULT now(),
            created_by text NOT NULL,
            PRIMARY KEY (team_id, resource_id, valid_from),
            CHECK (valid_until IS NULL OR valid_until >= valid_from)
        )"""
    )
    op.execute("CREATE INDEX team_member_resource_idx ON backlot.team_member (resource_id)")
    op.execute(
        """
        CREATE TABLE backlot.resource_calendar_period (
            resource_id uuid NOT NULL REFERENCES backlot.resource(id),
            valid_from date NOT NULL,
            valid_until date,
            calendar_id uuid NOT NULL REFERENCES backlot.work_calendar(id),
            percent smallint NOT NULL DEFAULT 100 CHECK (percent BETWEEN 1 AND 100),
            created_at timestamptz NOT NULL DEFAULT now(),
            created_by text NOT NULL,
            PRIMARY KEY (resource_id, valid_from),
            CHECK (valid_until IS NULL OR valid_until >= valid_from)
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.calendar_exception (
            id uuid PRIMARY KEY,
            calendar_id uuid REFERENCES backlot.work_calendar(id),
            resource_id uuid REFERENCES backlot.resource(id),
            date_from date NOT NULL,
            date_to date NOT NULL,
            kind text NOT NULL CHECK (kind IN ('holiday','leave','other_off','extra_work')),
            minutes_override smallint CHECK (minutes_override BETWEEN 0 AND 1440),
            label text CHECK (length(label) <= 200),
            source text NOT NULL CHECK (source IN ('manual','generated')),
            {_COMMON},
            CHECK (date_to >= date_from AND date_to - date_from <= 3660),
            CHECK ((calendar_id IS NULL) <> (resource_id IS NULL)),
            -- a holiday belongs to a calendar and a leave to a resource; extra work needs its minutes (the day's capacity)
            CHECK (kind <> 'holiday' OR calendar_id IS NOT NULL),
            CHECK (kind <> 'leave' OR resource_id IS NOT NULL),
            CHECK (kind <> 'extra_work' OR minutes_override IS NOT NULL)
        )"""
    )
    # Search (step 7, G2-07 section 3): the generated vector and the trigram indexes of the team (the code A, the name B).
    op.execute(
        "ALTER TABLE backlot.team ADD COLUMN search_vector tsvector GENERATED ALWAYS AS ("
        "setweight(to_tsvector('backlot.backlot_fold'::regconfig, coalesce(code, '')), 'A') || "
        "setweight(to_tsvector('backlot.backlot_hu'::regconfig, coalesce(name, '')), 'B') || "
        "setweight(to_tsvector('backlot.backlot_en'::regconfig, coalesce(name, '')), 'B') || "
        "setweight(to_tsvector('backlot.backlot_fold'::regconfig, coalesce(name, '')), 'B')) STORED"
    )
    op.execute("CREATE INDEX team_search_idx ON backlot.team USING gin (search_vector)")
    op.execute("CREATE INDEX team_code_trgm_idx ON backlot.team USING gin (backlot.f_norm(code) gin_trgm_ops)")
    op.execute("CREATE INDEX team_name_trgm_idx ON backlot.team USING gin (backlot.f_norm(name) gin_trgm_ops)")
    op.execute("CREATE INDEX calendar_exception_calendar_idx ON backlot.calendar_exception (calendar_id, date_from, date_to)")
    op.execute("CREATE INDEX calendar_exception_resource_idx ON backlot.calendar_exception (resource_id, date_from, date_to)")

    # Schedule scenarios (G2-15 3.2): only the differences from the live plan are kept, never a copy.
    op.execute(
        f"""
        CREATE TABLE backlot.schedule_scenario (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            name text NOT NULL CHECK (btrim(name) <> '' AND length(name) <= 200),
            note text CHECK (length(note) <= 2000),
            state text NOT NULL DEFAULT 'open' CHECK (state IN ('open','accepted','discarded')),
            accepted_at timestamptz,
            {_COMMON},
            UNIQUE (production_id, name),
            CHECK ((state = 'accepted') = (accepted_at IS NOT NULL))
        )"""
    )
    op.execute(
        """
        CREATE TABLE backlot.schedule_scenario_task (
            scenario_id uuid NOT NULL REFERENCES backlot.schedule_scenario(id) ON DELETE CASCADE,
            task_id uuid NOT NULL REFERENCES backlot.task(id),
            base_row_version integer NOT NULL CHECK (base_row_version >= 1),
            start_date date,
            due_date date,
            estimate_minutes integer CHECK (estimate_minutes >= 0),
            PRIMARY KEY (scenario_id, task_id),
            CHECK (start_date IS NULL OR due_date IS NULL OR due_date >= start_date)
        )"""
    )
    op.execute(
        """
        CREATE TABLE backlot.schedule_scenario_assignment (
            scenario_id uuid NOT NULL REFERENCES backlot.schedule_scenario(id) ON DELETE CASCADE,
            task_id uuid NOT NULL REFERENCES backlot.task(id),
            person_id uuid NOT NULL REFERENCES backlot.person(id),
            op text NOT NULL CHECK (op IN ('add','remove')),
            PRIMARY KEY (scenario_id, task_id, person_id)
        )"""
    )

    # The capacity rule in ONE place (G2-15 3.1); the load, the Gantt and the forecast all call it.
    # 1. the base: the calendar of the resource's period of that day (else the system calendar) x percent, Monday = 1;
    # 2. extra_work (of the calendar or of the resource) replaces the base with its minutes (a working Saturday);
    # 3. otherwise the calendar's holiday / other_off exceptions cap it (the smaller capacity wins);
    # 4. the resource's own leave / other_off cap it last, and so zero even an extra_work day.
    op.execute(
        """
        CREATE FUNCTION backlot.resource_day_capacity(p_resource uuid, p_day date) RETURNS integer
        LANGUAGE sql STABLE PARALLEL SAFE AS $$
            WITH period AS (
                SELECT p.calendar_id, p.percent
                FROM backlot.resource_calendar_period p
                WHERE p.resource_id = p_resource AND p.valid_from <= p_day AND (p.valid_until IS NULL OR p.valid_until >= p_day)
                ORDER BY p.valid_from DESC LIMIT 1
            ), cal AS (
                SELECT coalesce((SELECT calendar_id FROM period), (SELECT id FROM backlot.work_calendar WHERE code = 'default')) AS id,
                       coalesce((SELECT percent FROM period), 100) AS percent
            ), base AS (
                SELECT cal.id AS calendar_id,
                       round(coalesce(c.weekly_minutes[extract(isodow FROM p_day)::int], 0) * cal.percent / 100.0)::int AS minutes
                FROM cal LEFT JOIN backlot.work_calendar c ON c.id = cal.id
            ), ex AS (
                SELECT e.kind, e.minutes_override, e.resource_id IS NOT NULL AS own
                FROM backlot.calendar_exception e, base
                WHERE p_day BETWEEN e.date_from AND e.date_to AND (e.resource_id = p_resource OR e.calendar_id = base.calendar_id)
            ), day_base AS (
                SELECT coalesce((SELECT max(minutes_override) FROM ex WHERE kind = 'extra_work'), (SELECT minutes FROM base), 0) AS minutes,
                       EXISTS (SELECT 1 FROM ex WHERE kind = 'extra_work') AS extra
            ), capped AS (
                SELECT least(
                    d.minutes,
                    CASE WHEN d.extra THEN 1440 ELSE coalesce((SELECT min(coalesce(minutes_override, 0)) FROM ex
                                                                WHERE NOT own AND kind IN ('holiday','other_off')), 1440) END,
                    coalesce((SELECT min(coalesce(minutes_override, 0)) FROM ex WHERE own AND kind IN ('leave','other_off')), 1440)
                ) AS minutes
                FROM day_base d
            )
            SELECT least(greatest(minutes, 0), 1440) FROM capped
        $$"""
    )
    # the calendar a production uses (G2-15 2.3): its own, else '<country>-default', else the system calendar
    op.execute(
        """
        CREATE FUNCTION backlot.production_calendar(p_production uuid) RETURNS uuid LANGUAGE sql STABLE PARALLEL SAFE AS $$
            SELECT coalesce(
                (SELECT w.calendar_id FROM backlot.production_work_calendar w WHERE w.production_id = p_production),
                (SELECT c.id FROM backlot.work_calendar c JOIN backlot.production p ON lower(p.country) || '-default' = c.code
                 WHERE p.id = p_production),
                (SELECT id FROM backlot.work_calendar WHERE code = 'default'))
        $$"""
    )
    # the remaining work of a task (G2-15 4.1); the 16th step (TimeTracker) redefines the view with the recorded time
    op.execute(
        """
        CREATE VIEW backlot.task_remaining_minutes AS
        SELECT t.id AS task_id, t.production_id,
               CASE WHEN o.is_open THEN coalesce(t.estimate_minutes, 0) ELSE 0 END AS remaining_minutes,
               (o.is_open AND t.estimate_minutes IS NULL) AS no_estimate
        FROM backlot.task t
        JOIN backlot.status s ON s.id = t.status_id
        CROSS JOIN LATERAL (SELECT t.retired_at IS NULL AND s.category NOT IN ('closed','cancelled') AS is_open) o"""
    )


def downgrade() -> None:
    for statement in (
        "DROP VIEW backlot.task_remaining_minutes",
        "DROP FUNCTION backlot.production_calendar(uuid)",
        "DROP FUNCTION backlot.resource_day_capacity(uuid, date)",
        "DROP TABLE backlot.schedule_scenario_assignment",
        "DROP TABLE backlot.schedule_scenario_task",
        "DROP TABLE backlot.schedule_scenario",
        "DROP TABLE backlot.calendar_exception",
        "DROP TABLE backlot.resource_calendar_period",
        "DROP TABLE backlot.team_member",
        "DROP TABLE backlot.team",
        "DROP TABLE backlot.resource",
        "DROP TABLE backlot.production_work_calendar",
        "DROP TABLE backlot.work_calendar",
    ):
        op.execute(statement)
