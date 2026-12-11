"""Workflow Engine core (G2-04 section 6): definitions, instances, state periods, the overdue view.

Revision ID: 0004
Revises: 0003
"""

from __future__ import annotations

from alembic import op

revision = "0004"
down_revision = "0003"
branch_labels = None
depends_on = None

_KINDS = "'production','entity','task','version','document','delivery','archive'"


def upgrade() -> None:
    op.execute(
        f"""
        CREATE TABLE backlot.workflow_definition (
            id uuid PRIMARY KEY,
            code text NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{{1,63}}$'),
            version integer NOT NULL CHECK (version >= 1),
            production_id uuid REFERENCES backlot.production(id),
            target_kind text NOT NULL CHECK (target_kind IN ({_KINDS})),
            target_type_id uuid REFERENCES backlot.entity_type(id),
            state text NOT NULL DEFAULT 'draft' CHECK (state IN ('draft','active','retired')),
            definition jsonb NOT NULL CHECK (jsonb_typeof(definition) = 'object'),
            digest bytea CHECK (digest IS NULL OR length(digest) = 32),
            activated_at timestamptz,
            created_at  timestamptz NOT NULL DEFAULT now(),
            updated_at  timestamptz NOT NULL DEFAULT now(),
            created_by  text        NOT NULL,
            updated_by  text        NOT NULL,
            row_version integer     NOT NULL DEFAULT 1 CHECK (row_version >= 1),
            UNIQUE (code, version),
            CHECK ((target_kind = 'entity') = (target_type_id IS NOT NULL)),
            CHECK (state = 'draft' OR (digest IS NOT NULL AND activated_at IS NOT NULL))
        )"""
    )
    # One active definition per target; a production-specific one overrides the shared one (production_id NULL).
    op.execute(
        """
        CREATE UNIQUE INDEX workflow_definition_active_idx
            ON backlot.workflow_definition (target_kind, target_type_id, production_id) NULLS NOT DISTINCT
            WHERE state = 'active'"""
    )
    op.execute(
        """
        CREATE FUNCTION backlot.check_workflow_definition() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF TG_OP = 'DELETE' THEN
                IF OLD.state <> 'draft' THEN
                    RAISE EXCEPTION 'WF_DEFINITION_IMMUTABLE: an activated definition is never deleted' USING ERRCODE = 'P0001';
                END IF;
                RETURN OLD;
            END IF;
            IF OLD.state <> 'draft' AND (
                NEW.definition IS DISTINCT FROM OLD.definition OR NEW.code <> OLD.code OR NEW.version <> OLD.version
                OR NEW.target_kind <> OLD.target_kind OR NEW.target_type_id IS DISTINCT FROM OLD.target_type_id
                OR NEW.production_id IS DISTINCT FROM OLD.production_id OR NEW.digest IS DISTINCT FROM OLD.digest
            ) THEN
                RAISE EXCEPTION 'WF_DEFINITION_IMMUTABLE: an activated definition cannot change' USING ERRCODE = 'P0001';
            END IF;
            IF NEW.state <> OLD.state AND NOT (
                (OLD.state = 'draft' AND NEW.state = 'active') OR (OLD.state = 'active' AND NEW.state = 'retired')
            ) THEN
                RAISE EXCEPTION 'WF_DEFINITION_IMMUTABLE: state % -> % is not allowed', OLD.state, NEW.state USING ERRCODE = 'P0001';
            END IF;
            RETURN NEW;
        END $$"""
    )
    op.execute(
        """
        CREATE TRIGGER workflow_definition_guard BEFORE UPDATE OR DELETE ON backlot.workflow_definition
            FOR EACH ROW EXECUTE FUNCTION backlot.check_workflow_definition()"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.workflow_instance (
            subject_kind text NOT NULL CHECK (subject_kind IN ({_KINDS})),
            subject_id uuid NOT NULL,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            definition_id uuid NOT NULL REFERENCES backlot.workflow_definition(id),
            state_entered_at timestamptz NOT NULL,
            row_version integer NOT NULL DEFAULT 1 CHECK (row_version >= 1),
            PRIMARY KEY (subject_kind, subject_id)
        )"""
    )
    op.execute("CREATE INDEX workflow_instance_definition_idx ON backlot.workflow_instance (definition_id)")
    op.execute("CREATE INDEX workflow_instance_production_idx ON backlot.workflow_instance (production_id, subject_kind)")
    op.execute(
        f"""
        CREATE TABLE backlot.workflow_state_period (
            subject_kind text NOT NULL CHECK (subject_kind IN ({_KINDS})),
            subject_id uuid NOT NULL,
            status_code text NOT NULL,
            entered_at timestamptz NOT NULL,
            left_at timestamptz,
            PRIMARY KEY (subject_kind, subject_id, entered_at),
            CHECK (left_at IS NULL OR left_at >= entered_at)
        )"""
    )
    op.execute(
        "CREATE UNIQUE INDEX workflow_state_period_open_idx ON backlot.workflow_state_period (subject_kind, subject_id) "
        "WHERE left_at IS NULL"
    )
    # The deadline is computed at query time from the definition's ``deadlines`` and ``state_entered_at``; nothing is stored.
    op.execute(
        """
        CREATE VIEW backlot.workflow_overdue AS
        SELECT i.subject_kind, i.subject_id, i.production_id, s.code AS state, i.state_entered_at,
               (d.value ->> 'max_days')::integer AS max_days,
               i.state_entered_at + make_interval(days => (d.value ->> 'max_days')::integer) AS due_at
        FROM backlot.workflow_instance i
        JOIN backlot.workflow_definition df ON df.id = i.definition_id
        CROSS JOIN LATERAL jsonb_array_elements(COALESCE(df.definition -> 'deadlines', '[]'::jsonb)) AS d(value)
        JOIN LATERAL (
            SELECT p.status_id FROM backlot.production p WHERE i.subject_kind = 'production' AND p.id = i.subject_id
            UNION ALL
            SELECT e.status_id FROM backlot.production_entity e WHERE i.subject_kind = 'entity' AND e.id = i.subject_id
        ) cur ON true
        JOIN backlot.status s ON s.id = cur.status_id AND s.code = d.value ->> 'state'
        WHERE now() > i.state_entered_at + make_interval(days => (d.value ->> 'max_days')::integer)"""
    )


def downgrade() -> None:
    for statement in (
        "DROP VIEW backlot.workflow_overdue",
        "DROP TABLE backlot.workflow_state_period",
        "DROP TABLE backlot.workflow_instance",
        "DROP TABLE backlot.workflow_definition",
        "DROP FUNCTION backlot.check_workflow_definition()",
    ):
        op.execute(statement)
