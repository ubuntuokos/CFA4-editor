"""The searchable types and their fields (G2-07 section 5). The registry is the only source of field names, operators and SQL.

A user's filter never contributes SQL text: it names a field and an operator that the registry knows, and its values travel as bind
parameters. A later step adds its own type with ``register_type`` (SE-3: the registration surface), for example the asset in step 8.
"""

from __future__ import annotations

from dataclasses import dataclass

# operator sets per field kind
_EQ = frozenset({"eq", "ne", "in", "is_null"})
_ORDER = frozenset({"lt", "le", "gt", "ge", "between"})
OPS: dict[str, frozenset[str]] = {
    "text": frozenset({"eq", "ne", "in", "contains", "is_null"}),
    "enum": _EQ,  # a code (status, type): lower-case words
    "int": _EQ | _ORDER,
    "date": _EQ | _ORDER,
    "uuid": _EQ,
    "bool": frozenset({"eq"}),
    "entity_ref": _EQ | {"under"},  # a production element: itself or anything below it
    "link": frozenset({"linked_to"}),
}
SORTABLE = frozenset({"text", "enum", "int", "date"})

NOT_FINISHED = "('closed', 'cancelled')"  # the status categories that are not "open" (the same words as the task list and the dashboard)


@dataclass(frozen=True)
class Field:
    name: str
    sql: str  # an expression over the type's aliases (``x`` is the main table); it may use :actor_ref
    kind: str
    sortable: bool = True


@dataclass(frozen=True)
class SearchType:
    """One searchable object type. ``from_sql`` ends with the aliases the field expressions use; ``x`` is the main table."""

    name: str
    from_sql: str
    production_sql: str | None  # the production the object belongs to; None: visible to every member in M1 (organisations, people)
    title_sql: str
    code_sql: str | None
    status_sql: str | None
    path_sql: str | None
    snippet_sql: str | None  # the long text a highlighted snippet is cut from
    text_columns: tuple[str, ...]  # the folded columns the typo-tolerant and prefix paths read (trigram indexed)
    default_order: str  # ORDER BY without a text query (the id is always appended as the tie-break)
    fields: tuple[Field, ...] = ()
    retired_sql: str | None = "x.retired_at"
    scope_sql: str | None = None  # how an object without a production belongs to one (uses :production_id)
    text_search: bool = True  # False: no search_vector, so a free text never matches this type (filters still work)
    access_sql: str | None = None  # an extra visibility condition on top of the membership (uses :actor_ref)

    def field_map(self) -> dict[str, Field]:
        return {f.name: f for f in self.fields}


_STATUS = Field("status", "s.code", "enum")
_CATEGORY = Field("status_category", "s.category", "enum")

TYPES: dict[str, SearchType] = {}


def register_type(spec: SearchType) -> None:
    """Add (or replace) a searchable type. The step that owns the table also owns the vector column and the indexes."""
    TYPES[spec.name] = spec


register_type(
    SearchType(
        name="production",
        from_sql="backlot.production x JOIN backlot.status s ON s.id = x.status_id",
        production_sql="x.id",
        title_sql="x.title",
        code_sql="x.code",
        status_sql="s.code",
        path_sql=None,
        snippet_sql="x.description",
        text_columns=("x.code", "x.title"),
        default_order="x.code",
        fields=(
            Field("code", "x.code", "text"),
            Field("title", "x.title", "text"),
            _STATUS,
            _CATEGORY,
            Field("country", "x.country", "enum"),
            Field("planned_start", "x.planned_start", "date"),
            Field("planned_end", "x.planned_end", "date"),
        ),
        retired_sql=None,
    )
)
register_type(
    SearchType(
        name="organization",
        from_sql="backlot.organization x",
        production_sql=None,
        title_sql="x.name",
        code_sql=None,
        status_sql=None,
        path_sql=None,
        snippet_sql="x.notes",
        text_columns=("x.name",),
        default_order="x.name",
        fields=(Field("name", "x.name", "text"), Field("legal_name", "x.legal_name", "text"), Field("country", "x.country", "enum")),
        scope_sql="EXISTS (SELECT 1 FROM backlot.production_organization po WHERE po.organization_id = x.id AND po.production_id = :production_id)",
    )
)
register_type(
    SearchType(
        name="entity",
        from_sql=(
            "backlot.production_entity x JOIN backlot.entity_type et ON et.id = x.entity_type_id LEFT JOIN backlot.status s ON s.id = x.status_id"
        ),
        production_sql="x.production_id",
        title_sql="x.name",
        code_sql="x.code",
        status_sql="s.code",
        path_sql="x.path::text",
        snippet_sql="x.description",
        text_columns=("x.code", "x.name"),
        default_order="x.path",
        fields=(
            Field("code", "x.code", "text"),
            Field("name", "x.name", "text"),
            Field("entity_type", "et.code", "enum"),
            _STATUS,
            _CATEGORY,
            Field("parent_id", "x.parent_id", "uuid"),
            Field("tree", "x.id", "entity_ref", sortable=False),
            Field("links", "x.id", "link", sortable=False),
        ),
    )
)
register_type(
    SearchType(
        name="task",
        from_sql=(
            "backlot.task x JOIN backlot.status s ON s.id = x.status_id JOIN backlot.task_type tt ON tt.id = x.task_type_id "
            "LEFT JOIN backlot.production_entity te ON te.id = x.entity_id"
        ),
        production_sql="x.production_id",
        title_sql="x.title",
        code_sql=None,
        status_sql="s.code",
        path_sql="te.path::text",
        snippet_sql="x.description",
        text_columns=("x.title",),
        default_order="x.due_date ASC NULLS LAST, x.created_at",
        fields=(
            Field("title", "x.title", "text"),
            _STATUS,
            _CATEGORY,
            Field("task_type", "tt.code", "enum"),
            Field("priority", "x.priority", "enum"),
            Field("due_date", "x.due_date", "date"),
            Field("start_date", "x.start_date", "date"),
            Field("entity_id", "x.entity_id", "uuid"),
            Field("entity", "x.entity_id", "entity_ref", sortable=False),
            Field("parent_task_id", "x.parent_task_id", "uuid"),
            Field("assignee", "(SELECT ta.person_id FROM backlot.task_assignment ta WHERE ta.task_id = x.id AND ta.role = 'assignee' LIMIT 1)", "uuid", sortable=False),
            Field("open", f"(s.category NOT IN {NOT_FINISHED})", "bool", sortable=False),
            Field("overdue", f"(x.due_date < current_date AND s.category NOT IN {NOT_FINISHED})", "bool", sortable=False),
            Field("mine", "EXISTS (SELECT 1 FROM backlot.task_assignment ma JOIN backlot.person mp ON mp.id = ma.person_id WHERE ma.task_id = x.id AND mp.os_user_ref = :actor_ref)", "bool", sortable=False),
        ),
    )
)
register_type(
    SearchType(  # G2-16 section 5: the time entries; the detail is only for the person and the owner / producer (SEC-06)
        name="time_entry",
        from_sql=(
            "backlot.time_entry x JOIN backlot.person tp ON tp.id = x.person_id JOIN backlot.time_category tc ON tc.id = x.category_id "
            "JOIN backlot.timesheet ts ON ts.id = x.timesheet_id JOIN backlot.status s ON s.id = ts.status_id "
            "LEFT JOIN backlot.task tk ON tk.id = x.task_id LEFT JOIN backlot.production_entity te ON te.id = tk.entity_id"
        ),
        production_sql="x.production_id",
        title_sql="coalesce(tk.title, coalesce(tc.name, tc.code)) || ' · ' || x.minutes || ' min'",
        code_sql=None,
        status_sql="s.code",
        path_sql="te.path::text",
        snippet_sql="x.note",
        text_columns=(),
        default_order="x.work_date DESC, x.created_at",
        fields=(
            Field("production", "x.production_id", "uuid"),
            Field("task", "x.task_id", "uuid"),
            Field("entity", "tk.entity_id", "entity_ref", sortable=False),
            Field("person", "x.person_id", "uuid"),
            Field("category", "x.category_id", "uuid"),
            Field("date", "x.work_date", "date"),
            Field("minutes", "x.minutes", "int"),
            Field("kind", "x.kind", "enum"),
            _STATUS,
        ),
        text_search=False,
        access_sql=(
            "(tp.os_user_ref = :actor_ref OR EXISTS (SELECT 1 FROM backlot.production_member ap WHERE ap.production_id = x.production_id "
            "AND ap.actor_kind = :actor_kind AND ap.actor_ref = :actor_ref AND ap.role IN ('owner', 'producer')))"
        ),
    )
)
register_type(
    SearchType(  # G2-17 section 2: the calendar event (title, place, description) and the shooting day (label) are searchable
        name="calendar_event",
        from_sql="backlot.calendar_event x",
        production_sql="x.production_id",
        title_sql="x.title",
        code_sql=None,
        status_sql=None,
        path_sql=None,
        snippet_sql="x.description",
        text_columns=("x.title", "x.location_text"),
        default_order="x.first_start_utc, x.id",
        fields=(
            Field("title", "x.title", "text"),
            Field("location", "x.location_text", "text"),
            Field("start", "x.first_start_utc::date", "date"),
            Field("all_day", "x.all_day", "bool", sortable=False),
            Field("busy", "x.busy", "bool", sortable=False),
            Field("recurring", "(x.rrule IS NOT NULL)", "bool", sortable=False),
        ),
    )
)
register_type(
    SearchType(
        name="shooting_day",
        from_sql="backlot.shooting_day x",
        production_sql="x.production_id",
        title_sql="coalesce(x.label, 'Unit ' || x.unit) || ' · ' || x.shoot_date::text",
        code_sql=None,
        status_sql=None,
        path_sql=None,
        snippet_sql="x.note",
        text_columns=("x.label",),
        default_order="x.shoot_date, x.unit",
        fields=(
            Field("label", "x.label", "text"),
            Field("date", "x.shoot_date", "date"),
            Field("unit", "x.unit", "text"),
        ),
    )
)
register_type(
    SearchType(
        name="comment",
        from_sql="backlot.comment x",
        production_sql="x.production_id",
        title_sql="left(x.body, 120)",
        code_sql=None,
        status_sql=None,
        path_sql=None,
        snippet_sql="x.body",
        text_columns=(),
        default_order="x.created_at DESC",
        fields=(
            Field("subject_kind", "x.subject_kind", "enum"),
            Field("subject_id", "x.subject_id", "uuid"),
            Field("author", "x.author_person_id", "uuid"),
            Field("created", "x.created_at::date", "date"),
        ),
    )
)
register_type(
    SearchType(
        name="person",
        from_sql="backlot.person x",
        production_sql=None,
        title_sql="x.display_name",
        code_sql=None,
        status_sql=None,
        path_sql=None,
        snippet_sql=None,
        text_columns=("x.display_name",),
        default_order="x.display_name",
        fields=(Field("display_name", "x.display_name", "text"),),
        scope_sql=(
            "(EXISTS (SELECT 1 FROM backlot.production_member pm WHERE pm.production_id = :production_id AND pm.actor_ref = x.os_user_ref) "
            "OR EXISTS (SELECT 1 FROM backlot.task_assignment pa JOIN backlot.task pt ON pt.id = pa.task_id WHERE pa.person_id = x.id AND pt.production_id = :production_id) "
            "OR EXISTS (SELECT 1 FROM backlot.comment pc WHERE pc.author_person_id = x.id AND pc.production_id = :production_id))"
        ),
    )
)

register_type(
    SearchType(
        name="story",
        from_sql="backlot.story x JOIN backlot.status s ON s.id = x.status_id",
        production_sql="x.production_id",
        title_sql="x.title",
        code_sql="x.code",
        status_sql="s.code",
        path_sql=None,
        snippet_sql="x.summary",
        text_columns=("x.code", "x.title"),
        default_order="x.code",
        fields=(Field("code", "x.code", "text"), Field("title", "x.title", "text"), _STATUS, _CATEGORY, Field("owner", "x.owner_person_id", "uuid")),
        retired_sql="x.archived_at",
    )
)
register_type(
    SearchType(
        name="rundown",
        from_sql="backlot.rundown x JOIN backlot.status s ON s.id = x.status_id",
        production_sql="x.production_id",
        title_sql="x.title",
        code_sql="x.code",
        status_sql="s.code",
        path_sql=None,
        snippet_sql=None,
        text_columns=("x.code", "x.title"),
        default_order="x.planned_start ASC NULLS LAST, x.code",
        fields=(Field("code", "x.code", "text"), Field("title", "x.title", "text"), _STATUS, _CATEGORY, Field("planned_start", "x.planned_start", "date")),
        retired_sql="x.archived_at",
    )
)

# Resource Planning (step 15, G2-15): the team. A resource is found as its person (the "person" type); a team belongs to a production or
# to the organisation, and in M1 it is visible like the organisations (its name and code carry no personal data).
register_type(
    SearchType(
        name="team",
        from_sql="backlot.team x",
        production_sql=None,
        title_sql="x.name",
        code_sql="x.code",
        status_sql=None,
        path_sql=None,
        snippet_sql=None,
        text_columns=("x.code", "x.name"),
        default_order="x.name",
        fields=(Field("code", "x.code", "text"), Field("name", "x.name", "text"), Field("kind", "x.kind", "enum")),
        scope_sql="(x.production_id IS NULL OR x.production_id = :production_id)",
    )
)
