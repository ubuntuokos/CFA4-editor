"""Production Calendar (17th step, G2-17 sections 4, 5): calendar events, their occurrence overrides, participants, links and shooting days.

SPDX-License-Identifier: GPL-3.0-or-later

The calendar is a *view* over the tasks, milestones and calendar exceptions; only the event and the shooting day are its own data. An
event is stored in local time with its IANA zone (so a weekly 9:00 stays 9:00 across a change of summer time); the UTC bounds are for
pre-filtering only. A shooting day is complete here: the Shooting Schedule (23rd step) widens the same table.

Revision ID: 0012
Revises: 0011
"""

from __future__ import annotations

import sqlalchemy as sa
from alembic import op

revision = "0012"
down_revision = "0011"
branch_labels = None
depends_on = None

_COMMON = """
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    created_by  text        NOT NULL,
    updated_by  text        NOT NULL,
    row_version integer     NOT NULL DEFAULT 1 CHECK (row_version >= 1)
"""

# search (G2-17 section 2): the same generated vector and trigram index as the other types (migration 0008)
_VECTORS = {
    "calendar_event": (("title", "B", "t"), ("location_text", "B", "t"), ("description", "C", "t")),
    "shooting_day": (("label", "B", "t"), ("note", "C", "t")),
}
_TRIGRAMS = {"calendar_event": ("title", "location_text"), "shooting_day": ("label",)}


def _vector(columns: tuple[tuple[str, str, str], ...]) -> str:
    parts = []
    for column, weight, _kind in columns:
        for config in ("backlot.backlot_hu", "backlot.backlot_en", "backlot.backlot_fold"):
            parts.append(f"setweight(to_tsvector('{config}'::regconfig, coalesce({column}, '')), '{weight}')")
    return " || ".join(parts)


def upgrade() -> None:
    op.execute(
        f"""
        CREATE TABLE backlot.calendar_event (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            title text NOT NULL CHECK (length(title) BETWEEN 1 AND 300 AND btrim(title) <> ''),
            description text CHECK (description IS NULL OR length(description) <= 20000),
            location_text text CHECK (location_text IS NULL OR length(location_text) <= 500),
            tz text NOT NULL CHECK (btrim(tz) <> '' AND length(tz) <= 64),
            all_day boolean NOT NULL DEFAULT false,
            start_local timestamp NOT NULL,
            end_local timestamp NOT NULL,
            busy boolean NOT NULL DEFAULT true,
            rrule text CHECK (rrule IS NULL OR length(rrule) <= 500),
            series_split_from_id uuid REFERENCES backlot.calendar_event(id),
            external_uid text CHECK (external_uid IS NULL OR length(external_uid) <= 255),
            first_start_utc timestamptz NOT NULL,
            last_end_utc timestamptz,
            retired_at timestamptz,
            {_COMMON},
            CONSTRAINT calendar_event_span_check CHECK (end_local > start_local),
            CONSTRAINT calendar_event_all_day_check CHECK (NOT all_day OR (start_local::time = '00:00' AND end_local::time = '00:00')),
            CONSTRAINT calendar_event_uid_key UNIQUE (production_id, external_uid)
        )"""
    )
    op.execute("CREATE INDEX calendar_event_range ON backlot.calendar_event (production_id, first_start_utc)")
    op.execute(
        """
        CREATE TABLE backlot.calendar_event_override (
            event_id uuid NOT NULL REFERENCES backlot.calendar_event(id) ON DELETE CASCADE,
            occurrence_local timestamp NOT NULL,
            kind text NOT NULL CHECK (kind IN ('cancelled', 'modified')),
            title text CHECK (title IS NULL OR (length(title) BETWEEN 1 AND 300 AND btrim(title) <> '')),
            location_text text CHECK (location_text IS NULL OR length(location_text) <= 500),
            start_local timestamp,
            end_local timestamp,
            PRIMARY KEY (event_id, occurrence_local),
            CONSTRAINT calendar_event_override_fields_check CHECK (
                kind = 'modified' OR (title IS NULL AND location_text IS NULL AND start_local IS NULL AND end_local IS NULL)),
            CONSTRAINT calendar_event_override_span_check CHECK (start_local IS NULL OR end_local IS NULL OR end_local > start_local)
        )"""
    )
    op.execute(
        """
        CREATE TABLE backlot.calendar_event_participant (
            event_id uuid NOT NULL REFERENCES backlot.calendar_event(id) ON DELETE CASCADE,
            person_id uuid NOT NULL REFERENCES backlot.person(id),
            PRIMARY KEY (event_id, person_id)
        )"""
    )
    op.execute(
        """
        CREATE TABLE backlot.calendar_event_link (
            event_id uuid NOT NULL REFERENCES backlot.calendar_event(id) ON DELETE CASCADE,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            subject_kind text NOT NULL CHECK (length(subject_kind) BETWEEN 1 AND 40),
            subject_id uuid NOT NULL,
            PRIMARY KEY (event_id, subject_kind, subject_id)
        )"""
    )
    op.execute(
        f"""
        CREATE TABLE backlot.shooting_day (
            id uuid PRIMARY KEY,
            production_id uuid NOT NULL REFERENCES backlot.production(id),
            shoot_date date NOT NULL,
            unit text NOT NULL DEFAULT '1' CHECK (length(unit) BETWEEN 1 AND 40 AND btrim(unit) <> ''),
            label text CHECK (label IS NULL OR length(label) <= 200),
            note text CHECK (note IS NULL OR length(note) <= 5000),
            retired_at timestamptz,
            {_COMMON},
            CONSTRAINT shooting_day_key UNIQUE (production_id, shoot_date, unit)
        )"""
    )
    for table, columns in _VECTORS.items():
        op.execute(f"ALTER TABLE backlot.{table} ADD COLUMN search_vector tsvector GENERATED ALWAYS AS ({_vector(columns)}) STORED")
        op.execute(f"CREATE INDEX {table}_search_idx ON backlot.{table} USING gin (search_vector)")
    for table, trigram_columns in _TRIGRAMS.items():
        for column in trigram_columns:
            op.execute(f"CREATE INDEX {table}_{column}_trgm_idx ON backlot.{table} USING gin (backlot.f_norm({column}) gin_trgm_ops)")


def downgrade() -> None:
    for table in ("shooting_day", "calendar_event_link", "calendar_event_participant", "calendar_event_override", "calendar_event"):
        op.execute(sa.text(f"DROP TABLE backlot.{table}"))
