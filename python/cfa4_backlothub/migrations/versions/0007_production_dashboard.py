"""Production Dashboard (G2-06 section 5): saved layouts per person, the one definition of "overdue", an index for the matrix.

Revision ID: 0007
Revises: 0006
"""

from __future__ import annotations

from alembic import op

revision = "0007"
down_revision = "0006"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.execute(
        """
        CREATE TABLE backlot.dashboard_layout (
            id            uuid PRIMARY KEY,
            person_id     uuid NOT NULL REFERENCES backlot.person(id),
            production_id uuid REFERENCES backlot.production(id) ON DELETE CASCADE,
            name          text NOT NULL CHECK (name <> '' AND length(name) <= 200),
            layout        jsonb NOT NULL CHECK (jsonb_typeof(layout) = 'array' AND jsonb_array_length(layout) <= 60),
            is_default    boolean NOT NULL DEFAULT false,
            created_at  timestamptz NOT NULL DEFAULT now(),
            updated_at  timestamptz NOT NULL DEFAULT now(),
            created_by  text        NOT NULL,
            updated_by  text        NOT NULL,
            row_version integer     NOT NULL DEFAULT 1 CHECK (row_version >= 1)
        )"""
    )
    op.execute("CREATE UNIQUE INDEX dashboard_layout_default_idx ON backlot.dashboard_layout (person_id, production_id) NULLS NOT DISTINCT WHERE is_default")
    op.execute("CREATE UNIQUE INDEX dashboard_layout_name_idx ON backlot.dashboard_layout (person_id, production_id, name) NULLS NOT DISTINCT")
    # the one definition of "overdue": the due date has passed and the task is not finished or cancelled (the task list's overdue filter says the same)
    op.execute(
        """
        CREATE VIEW backlot.task_overdue AS
        SELECT tk.id, tk.production_id, tk.entity_id, tk.task_type_id, tk.title, tk.due_date, s.code AS status_code, s.category AS status_category
        FROM backlot.task tk
        JOIN backlot.status s ON s.id = tk.status_id
        WHERE tk.retired_at IS NULL AND tk.due_date < current_date AND s.category NOT IN ('closed', 'cancelled')"""
    )
    op.execute("CREATE INDEX task_matrix_idx ON backlot.task (production_id, task_type_id, status_id) WHERE retired_at IS NULL")


def downgrade() -> None:
    for statement in ("DROP INDEX backlot.task_matrix_idx", "DROP VIEW backlot.task_overdue", "DROP TABLE backlot.dashboard_layout"):
        op.execute(statement)
