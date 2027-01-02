"""SQLAlchemy Core tables of the ``backlot`` schema (they mirror the Alembic migrations; a test compares them)."""

from __future__ import annotations

from typing import Any

from sqlalchemy import (
    CHAR,
    BigInteger,
    TIMESTAMP,
    Boolean,
    Column,
    Date,
    Integer,
    LargeBinary,
    MetaData,
    SmallInteger,
    Table,
    Text,
    Uuid,
    cast,
    func,
)
from sqlalchemy.dialects.postgresql import ARRAY, JSONB
from sqlalchemy.types import UserDefinedType

metadata = MetaData(schema="backlot")


class Ltree(UserDefinedType[str]):
    """PostgreSQL ``ltree`` as text on the Python side (bound with ``text2ltree``, read back with a cast to text)."""

    cache_ok = True

    def get_col_spec(self, **kw: Any) -> str:
        return "ltree"

    def bind_expression(self, bindvalue: Any) -> Any:
        return func.text2ltree(bindvalue)

    def column_expression(self, colexpr: Any) -> Any:
        return cast(colexpr, Text)


def _common() -> list[Column[Any]]:
    return [
        Column("created_at", TIMESTAMP(timezone=True), nullable=False),
        Column("updated_at", TIMESTAMP(timezone=True), nullable=False),
        Column("created_by", Text, nullable=False),
        Column("updated_by", Text, nullable=False),
        Column("row_version", Integer, nullable=False),
    ]


country = Table("country", metadata, Column("code", CHAR(2), primary_key=True), Column("name", Text, nullable=False))

currency = Table(
    "currency",
    metadata,
    Column("code", CHAR(3), primary_key=True),
    Column("exponent", SmallInteger, nullable=False),
    Column("name_key", Text, nullable=False),
    Column("active", Boolean, nullable=False),
)

status_list = Table(
    "status_list",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("target", Text, nullable=False),
    *_common(),
)

status = Table(
    "status",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("status_list_id", Uuid, nullable=False),
    Column("code", Text, nullable=False),
    Column("label_key", Text, nullable=False),
    Column("ordinal", SmallInteger, nullable=False),
    Column("category", Text, nullable=False),
    *_common(),
)

production_type = Table(
    "production_type",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("label_key", Text, nullable=False),
    Column("status_list_id", Uuid, nullable=False),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

# ``production.production_id`` is a generated column (= id) the database keeps; it is never written, so it is not mapped.
production = Table(
    "production",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("title", Text, nullable=False),
    Column("type_id", Uuid, nullable=False),
    Column("status_id", Uuid, nullable=False),
    Column("country", CHAR(2), nullable=False),
    Column("currency", CHAR(3), nullable=False),
    Column("reference_currency", CHAR(3), nullable=False),
    Column("fps_num", Integer, nullable=False),
    Column("fps_den", Integer, nullable=False),
    Column("width", Integer),
    Column("height", Integer),
    Column("pixel_aspect_num", Integer, nullable=False),
    Column("pixel_aspect_den", Integer, nullable=False),
    Column("start_timecode", Text),
    Column("episode_count", Integer),
    Column("planned_start", Date),
    Column("planned_end", Date),
    Column("description", Text),
    Column("settings", JSONB, nullable=False),
    *_common(),
)

production_member = Table(
    "production_member",
    metadata,
    Column("production_id", Uuid, primary_key=True),
    Column("actor_kind", Text, primary_key=True),
    Column("actor_ref", Text, primary_key=True),
    Column("role", Text, nullable=False),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_by", Text, nullable=False),
)

milestone = Table(
    "milestone",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("name", Text, nullable=False),
    Column("due_date", Date, nullable=False),
    Column("done_at", TIMESTAMP(timezone=True)),
    Column("ordinal", SmallInteger, nullable=False),
    *_common(),
)

organization = Table(
    "organization",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("name", Text, nullable=False),
    Column("legal_name", Text),
    Column("country", CHAR(2)),
    Column("registration_no", Text),
    Column("tax_no", Text),
    Column("notes", Text),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

production_organization = Table(
    "production_organization",
    metadata,
    Column("production_id", Uuid, primary_key=True),
    Column("organization_id", Uuid, primary_key=True),
    Column("role", Text, primary_key=True),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_by", Text, nullable=False),
)

entity_type = Table(
    "entity_type",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("label_key", Text, nullable=False),
    Column("kind", Text, nullable=False),
    Column("icon", Text),
    Column("has_timing", Boolean, nullable=False),
    Column("status_list_id", Uuid),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

structure_template = Table(
    "structure_template",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("label_key", Text, nullable=False),
    Column("production_type_id", Uuid),
    *_common(),
)

# The two rule tables have no primary key in the database (a unique constraint with NULLS NOT DISTINCT); the whole row is the key here.
structure_template_rule = Table(
    "structure_template_rule",
    metadata,
    Column("template_id", Uuid, primary_key=True),
    Column("parent_type_id", Uuid, primary_key=True, nullable=True),
    Column("child_type_id", Uuid, primary_key=True),
)

production_structure_rule = Table(
    "production_structure_rule",
    metadata,
    Column("production_id", Uuid, primary_key=True),
    Column("parent_type_id", Uuid, primary_key=True, nullable=True),
    Column("child_type_id", Uuid, primary_key=True),
)

production_entity = Table(
    "production_entity",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("entity_type_id", Uuid, nullable=False),
    Column("parent_id", Uuid),
    Column("path", Ltree, nullable=False),
    Column("code", Text, nullable=False),
    Column("name", Text, nullable=False),
    Column("ordinal", Integer, nullable=False),
    Column("status_id", Uuid),
    Column("description", Text),
    Column("metadata", JSONB, nullable=False),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

entity_timing = Table(
    "entity_timing",
    metadata,
    Column("entity_id", Uuid, primary_key=True),
    Column("frame_in", Integer, nullable=False),
    Column("frame_out", Integer, nullable=False),
    Column("handle_in", Integer, nullable=False),
    Column("handle_out", Integer, nullable=False),
    Column("otio_ref", Text),
    Column("edit_project_ref", Uuid),
)

entity_link = Table(
    "entity_link",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("from_id", Uuid, nullable=False),
    Column("to_id", Uuid, nullable=False),
    Column("link_type", Text, nullable=False),
    Column("metadata", JSONB, nullable=False),
    *_common(),
)

# ---- Workflow Engine core (G2-04 section 6, migration 0004)

workflow_definition = Table(
    "workflow_definition",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("version", Integer, nullable=False),
    Column("production_id", Uuid),
    Column("target_kind", Text, nullable=False),
    Column("target_type_id", Uuid),
    Column("state", Text, nullable=False),
    Column("definition", JSONB, nullable=False),
    Column("digest", LargeBinary),
    Column("activated_at", TIMESTAMP(timezone=True)),
    *_common(),
)

workflow_instance = Table(
    "workflow_instance",
    metadata,
    Column("subject_kind", Text, primary_key=True),
    Column("subject_id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("definition_id", Uuid, nullable=False),
    Column("state_entered_at", TIMESTAMP(timezone=True), nullable=False),
    Column("row_version", Integer, nullable=False),
)

workflow_state_period = Table(
    "workflow_state_period",
    metadata,
    Column("subject_kind", Text, primary_key=True),
    Column("subject_id", Uuid, primary_key=True),
    Column("status_code", Text, nullable=False),
    Column("entered_at", TIMESTAMP(timezone=True), primary_key=True),
    Column("left_at", TIMESTAMP(timezone=True)),
)

# ---- Task Management (G2-05 section 4, migration 0006)

person = Table(
    "person",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("display_name", Text, nullable=False),
    Column("anonymized_at", TIMESTAMP(timezone=True)),
    Column("os_user_ref", Text),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

task_type = Table(
    "task_type",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("label_key", Text, nullable=False),
    Column("applies_to_entity_type_id", Uuid),
    Column("default_workflow_code", Text, nullable=False),
    Column("color", Text),
    Column("ordinal", SmallInteger, nullable=False),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

task_recurrence = Table(
    "task_recurrence",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("template", JSONB, nullable=False),
    Column("rrule", Text, nullable=False),
    Column("dtstart", Date, nullable=False),
    Column("until", Date),
    Column("materialized_until", Date),
    Column("active", Boolean, nullable=False),
    *_common(),
)

task = Table(
    "task",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("entity_id", Uuid),
    Column("parent_task_id", Uuid),
    Column("task_type_id", Uuid, nullable=False),
    Column("title", Text, nullable=False),
    Column("description", Text),
    Column("status_id", Uuid, nullable=False),
    Column("priority", Text, nullable=False),
    Column("estimate_minutes", Integer),
    Column("start_date", Date),
    Column("due_date", Date),
    Column("actual_start_at", TIMESTAMP(timezone=True)),
    Column("actual_end_at", TIMESTAMP(timezone=True)),
    Column("recurrence_id", Uuid),
    Column("occurrence_date", Date),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

task_assignment = Table(
    "task_assignment",
    metadata,
    Column("task_id", Uuid, primary_key=True),
    Column("person_id", Uuid, primary_key=True),
    Column("role", Text, primary_key=True),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_by", Text, nullable=False),
)

task_dependency = Table(
    "task_dependency",
    metadata,
    Column("predecessor_id", Uuid, primary_key=True),
    Column("successor_id", Uuid, primary_key=True),
    Column("kind", Text, nullable=False),
    Column("lag_days", Integer, nullable=False),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_by", Text, nullable=False),
)

comment = Table(
    "comment",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("subject_kind", Text, nullable=False),
    Column("subject_id", Uuid, nullable=False),
    Column("author_person_id", Uuid, nullable=False),
    Column("body", Text, nullable=False),
    Column("reply_to_id", Uuid),
    Column("transition_code", Text),
    Column("edited_at", TIMESTAMP(timezone=True)),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

dashboard_layout = Table(
    "dashboard_layout",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("person_id", Uuid, nullable=False),
    Column("production_id", Uuid),
    Column("name", Text, nullable=False),
    Column("layout", JSONB, nullable=False),
    Column("is_default", Boolean, nullable=False),
    *_common(),
)

saved_search = Table(
    "saved_search",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("person_id", Uuid, nullable=False),
    Column("production_id", Uuid),
    Column("name", Text, nullable=False),
    Column("query", JSONB, nullable=False),
    Column("shared", Boolean, nullable=False),
    *_common(),
)

story = Table(
    "story",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("code", Text, nullable=False),
    Column("title", Text, nullable=False),
    Column("summary", Text),
    Column("owner_person_id", Uuid),
    Column("status_id", Uuid, nullable=False),
    Column("planned_duration_tick", BigInteger),
    Column("script_ref", JSONB(none_as_null=True)),
    Column("archived_at", TIMESTAMP(timezone=True)),
    Column("current_version", Integer, nullable=False),
    *_common(),
)

story_version = Table(
    "story_version",
    metadata,
    Column("story_id", Uuid, primary_key=True),
    Column("version", Integer, primary_key=True),
    Column("snapshot", JSONB, nullable=False),
    Column("note", Text),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_by", Text, nullable=False),
)

rundown = Table(
    "rundown",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("code", Text, nullable=False),
    Column("title", Text, nullable=False),
    Column("air_ref", Text),
    Column("planned_start", TIMESTAMP(timezone=True)),
    Column("status_id", Uuid, nullable=False),
    Column("archived_at", TIMESTAMP(timezone=True)),
    *_common(),
)

rundown_block = Table(
    "rundown_block",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("rundown_id", Uuid, nullable=False),
    Column("position", Integer),
    Column("title", Text, nullable=False),
    Column("deleted_at", TIMESTAMP(timezone=True)),
    *_common(),
)

rundown_item = Table(
    "rundown_item",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("rundown_id", Uuid, nullable=False),
    Column("block_id", Uuid, nullable=False),
    Column("story_id", Uuid, nullable=False),
    Column("position", Integer),
    Column("planned_duration_tick", BigInteger, nullable=False),
    Column("actual_duration_tick", BigInteger),
    Column("note", Text),
    Column("deleted_at", TIMESTAMP(timezone=True)),
    *_common(),
)

story_link = Table(
    "story_link",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("story_id", Uuid, nullable=False),
    Column("kind", Text, nullable=False),
    Column("ref_id", Text, nullable=False),
    Column("ref_sha256", LargeBinary),
    Column("deleted_at", TIMESTAMP(timezone=True)),
    *_common(),
)

work_calendar = Table(
    "work_calendar",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("name", Text, nullable=False),
    Column("country", CHAR(2)),
    Column("weekly_minutes", ARRAY(SmallInteger), nullable=False),
    *_common(),
)

production_work_calendar = Table(
    "production_work_calendar",
    metadata,
    Column("production_id", Uuid, primary_key=True),
    Column("calendar_id", Uuid, nullable=False),
    Column("updated_at", TIMESTAMP(timezone=True), nullable=False),
    Column("updated_by", Text, nullable=False),
)

resource = Table(
    "resource",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("kind", Text, nullable=False),
    Column("person_id", Uuid, nullable=False),
    Column("roles", ARRAY(Text), nullable=False),
    Column("note", Text),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

team = Table(
    "team",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("code", Text, nullable=False),
    Column("name", Text, nullable=False),
    Column("label_key", Text),
    Column("kind", Text, nullable=False),
    Column("production_id", Uuid),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

team_member = Table(
    "team_member",
    metadata,
    Column("team_id", Uuid, primary_key=True),
    Column("resource_id", Uuid, primary_key=True),
    Column("valid_from", Date, primary_key=True),
    Column("valid_until", Date),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_by", Text, nullable=False),
)

resource_calendar_period = Table(
    "resource_calendar_period",
    metadata,
    Column("resource_id", Uuid, primary_key=True),
    Column("valid_from", Date, primary_key=True),
    Column("valid_until", Date),
    Column("calendar_id", Uuid, nullable=False),
    Column("percent", SmallInteger, nullable=False),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_by", Text, nullable=False),
)

calendar_exception = Table(
    "calendar_exception",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("calendar_id", Uuid),
    Column("resource_id", Uuid),
    Column("date_from", Date, nullable=False),
    Column("date_to", Date, nullable=False),
    Column("kind", Text, nullable=False),
    Column("minutes_override", SmallInteger),
    Column("label", Text),
    Column("source", Text, nullable=False),
    *_common(),
)

schedule_scenario = Table(
    "schedule_scenario",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("name", Text, nullable=False),
    Column("note", Text),
    Column("state", Text, nullable=False),
    Column("accepted_at", TIMESTAMP(timezone=True)),
    *_common(),
)

schedule_scenario_task = Table(
    "schedule_scenario_task",
    metadata,
    Column("scenario_id", Uuid, primary_key=True),
    Column("task_id", Uuid, primary_key=True),
    Column("base_row_version", Integer, nullable=False),
    Column("start_date", Date),
    Column("due_date", Date),
    Column("estimate_minutes", Integer),
)

schedule_scenario_assignment = Table(
    "schedule_scenario_assignment",
    metadata,
    Column("scenario_id", Uuid, primary_key=True),
    Column("task_id", Uuid, primary_key=True),
    Column("person_id", Uuid, primary_key=True),
    Column("op", Text, nullable=False),
)

# ---- TimeTracker (migration 0011, G2-16 section 4)
time_category = Table(
    "time_category",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid),
    Column("code", Text, nullable=False),
    Column("label_key", Text, nullable=False),
    Column("name", Text),
    Column("requires_task", Boolean, nullable=False),
    Column("ordinal", SmallInteger, nullable=False),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

time_timer = Table(
    "time_timer",
    metadata,
    Column("person_id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("task_id", Uuid),
    Column("category_id", Uuid, nullable=False),
    Column("note", Text),
    Column("started_at", TIMESTAMP(timezone=True), nullable=False),
    Column("created_at", TIMESTAMP(timezone=True), nullable=False),
)

timesheet = Table(
    "timesheet",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("person_id", Uuid, nullable=False),
    Column("week_start", Date, nullable=False),
    Column("status_id", Uuid, nullable=False),
    Column("submitted_at", TIMESTAMP(timezone=True)),
    Column("decided_at", TIMESTAMP(timezone=True)),
    *_common(),
)

time_entry = Table(
    "time_entry",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("timesheet_id", Uuid, nullable=False),
    Column("person_id", Uuid, nullable=False),
    Column("task_id", Uuid),
    Column("category_id", Uuid, nullable=False),
    Column("kind", Text, nullable=False),
    Column("source", Text, nullable=False),
    Column("work_date", Date, nullable=False),
    Column("started_at", TIMESTAMP(timezone=True)),
    Column("ended_at", TIMESTAMP(timezone=True)),
    Column("minutes", Integer, nullable=False),
    Column("note", Text),
    Column("corrects_entry_id", Uuid),
    Column("split_group_id", Uuid),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

calendar_event = Table(
    "calendar_event",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("title", Text, nullable=False),
    Column("description", Text),
    Column("location_text", Text),
    Column("tz", Text, nullable=False),
    Column("all_day", Boolean, nullable=False),
    Column("start_local", TIMESTAMP(timezone=False), nullable=False),
    Column("end_local", TIMESTAMP(timezone=False), nullable=False),
    Column("busy", Boolean, nullable=False),
    Column("rrule", Text),
    Column("series_split_from_id", Uuid),
    Column("external_uid", Text),
    Column("first_start_utc", TIMESTAMP(timezone=True), nullable=False),
    Column("last_end_utc", TIMESTAMP(timezone=True)),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)

calendar_event_override = Table(
    "calendar_event_override",
    metadata,
    Column("event_id", Uuid, primary_key=True),
    Column("occurrence_local", TIMESTAMP(timezone=False), primary_key=True),
    Column("kind", Text, nullable=False),
    Column("title", Text),
    Column("location_text", Text),
    Column("start_local", TIMESTAMP(timezone=False)),
    Column("end_local", TIMESTAMP(timezone=False)),
)

calendar_event_participant = Table(
    "calendar_event_participant",
    metadata,
    Column("event_id", Uuid, primary_key=True),
    Column("person_id", Uuid, primary_key=True),
)

calendar_event_link = Table(
    "calendar_event_link",
    metadata,
    Column("event_id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("subject_kind", Text, primary_key=True),
    Column("subject_id", Uuid, primary_key=True),
)

shooting_day = Table(
    "shooting_day",
    metadata,
    Column("id", Uuid, primary_key=True),
    Column("production_id", Uuid, nullable=False),
    Column("shoot_date", Date, nullable=False),
    Column("unit", Text, nullable=False),
    Column("label", Text),
    Column("note", Text),
    Column("retired_at", TIMESTAMP(timezone=True)),
    *_common(),
)
