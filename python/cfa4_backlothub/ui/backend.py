"""The UI's only door to the service: ``Backend.call`` runs one command and raises ``BackendError`` with the stable error code."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlalchemy import Engine

from cfa4_qt.i18n import N_, tr

from ..commands import run_command
from ..db.uow import Actor

# error code -> the plain sentence shown to the person (the code itself is kept for the log)
_MESSAGES = {
    "TASK_NOT_FOUND": N_("The task no longer exists."),
    "TASK_DATES_INVALID": N_("The due date is before the start date."),
    "TASK_SUBTASK_DEPTH": N_("Subtasks can be nested at most three levels deep."),
    "TASK_DEPENDENCY_CYCLE": N_("This dependency would make the tasks wait for each other."),
    "TASK_CROSS_PRODUCTION": N_("The two tasks belong to different productions."),
    "TASK_TYPE_MISMATCH": N_("The element does not accept this kind of task."),
    "TASK_IN_USE": N_("The task has subtasks or history and cannot be deleted; retire it instead."),
    "WORKFLOW_GUARD_FAILED": N_("This step is not allowed yet."),
    "WORKFLOW_COMMENT_REQUIRED": N_("This step needs a comment."),
    "PERMISSION_DENIED": N_("You are not allowed to do this."),
    "STALE_REVISION": N_("Someone else changed this meanwhile. Refresh and try again."),
    "COMMENT_TOO_LONG": N_("The comment is too long."),
    "SEARCH_QUERY_INVALID": N_("The search could not be understood."),
    "SEARCH_FIELD_UNKNOWN": N_("This saved search uses a field that no longer exists. Edit it to continue."),
    "SEARCH_OPERATOR_INVALID": N_("This comparison cannot be used on that field."),
    "SEARCH_FILTER_TOO_COMPLEX": N_("The filter is too complex."),
    "SEARCH_TIMEOUT": N_("The search took too long. Make it more specific."),
    "SEARCH_TYPE_UNKNOWN": N_("This kind of object cannot be searched."),
    "SAVED_SEARCH_NOT_FOUND": N_("The saved search no longer exists."),
    "TIME_ENTRY_INVALID": N_("This time entry cannot be saved as it is."),
    "TIME_ENTRY_TOO_SHORT": N_("The time is shorter than half a minute."),
    "TIME_ENTRY_OVERLAP": N_("This overlaps another entry of yours."),
    "TIME_TIMER_RUNNING": N_("A timer is already running."),
    "TIME_TIMER_STALE": N_("The timer is too old to stop; discard it and add the entry by hand."),
    "TIME_TIMER_NOT_FOUND": N_("No timer is running."),
    "TIME_TIMESHEET_LOCKED": N_("The timesheet is submitted or approved and cannot be changed."),
    "TIME_TASK_RETIRED": N_("This task is retired."),
    "CALENDAR_EVENT_INVALID": N_("This event cannot be saved as it is."),
    "CALENDAR_EVENT_NOT_FOUND": N_("The event no longer exists."),
    "CALENDAR_TIMEZONE_UNKNOWN": N_("This time zone is not known. Use a name such as Europe/Budapest."),
    "CALENDAR_OCCURRENCE_NOT_FOUND": N_("That occurrence does not exist."),
    "CALENDAR_RANGE_TOO_LARGE": N_("That range is too large."),
    "CALENDAR_LAYER_FAILED": N_("A layer of the calendar could not be shown."),
    "RECURRENCE_RULE_INVALID": N_("The repeat rule is not valid."),
    "SHOOTING_DAY_EXISTS": N_("There is already a shooting day for that date and unit."),
    "SHOOTING_DAY_INVALID": N_("This shooting day cannot be saved as it is."),
    "WF_GUARD_FAILED": N_("This step is not allowed yet."),
    "DB_UNAVAILABLE": N_("The database is not reachable."),
}


class BackendError(Exception):
    def __init__(self, code: str, detail: str = "") -> None:
        super().__init__(f"{code}: {detail}")
        self.code = code
        self.detail = detail

    def message(self) -> str:
        known = _MESSAGES.get(self.code)
        return tr(known) if known else tr(N_("The command was refused:")) + f" {self.code}"


class Backend:
    def __init__(self, engine: Engine, actor: Actor | None = None) -> None:
        self.engine = engine
        self.actor = actor  # None = the operating-system user (the normal case)

    def call(self, command_id: str, params: Mapping[str, Any] | None = None) -> Any:
        result = run_command(self.engine, command_id, params, self.actor)
        if not result.get("ok"):
            raise BackendError(str(result.get("code", "INTERNAL_ERROR")), str(result.get("detail", "")))
        return result.get("result")
