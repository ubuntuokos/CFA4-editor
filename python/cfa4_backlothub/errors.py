"""BacklotHub errors: every error has a stable English code; the UI translates it (BacklotHub #16)."""

from __future__ import annotations


class BacklotError(Exception):
    """Base of all BacklotHub errors. ``code`` is the stable machine-readable code."""

    code = "BACKLOT_ERROR"

    def __init__(self, detail: str = "") -> None:
        super().__init__(f"{self.code}: {detail}" if detail else self.code)
        self.detail = detail


class InvalidInput(BacklotError):
    code = "INPUT_INVALID"


class ProductionCodeTaken(BacklotError):
    code = "PRODUCTION_CODE_TAKEN"


class ProductionNotFound(BacklotError):
    code = "PRODUCTION_NOT_FOUND"


class StatusNotInList(BacklotError):
    code = "STATUS_NOT_IN_LIST"


class TypeUnknown(BacklotError):
    code = "PRODUCTION_TYPE_UNKNOWN"


class CurrencyUnknown(BacklotError):
    code = "CURRENCY_UNKNOWN"


class CountryUnknown(BacklotError):
    code = "COUNTRY_UNKNOWN"


class FpsInvalid(BacklotError):
    code = "FPS_INVALID"


class ConflictStaleVersion(BacklotError):
    code = "CONFLICT_STALE_VERSION"


class PermissionDenied(BacklotError):
    code = "PERMISSION_DENIED"


class DatabaseUnavailable(BacklotError):
    code = "DB_UNAVAILABLE"


class MilestoneNotFound(BacklotError):
    code = "MILESTONE_NOT_FOUND"


class MilestoneDone(BacklotError):
    code = "MILESTONE_DONE"


class OrganizationNotFound(BacklotError):
    code = "ORGANIZATION_NOT_FOUND"


class OrganizationInUse(BacklotError):
    code = "ORGANIZATION_IN_USE"


class OrganizationRetired(BacklotError):
    code = "ORGANIZATION_RETIRED"


class OrganizationAlreadyLinked(BacklotError):
    code = "ORGANIZATION_ALREADY_LINKED"


class OrganizationNotLinked(BacklotError):
    code = "ORGANIZATION_NOT_LINKED"


class ConfigCodeTaken(BacklotError):
    code = "CONFIG_CODE_TAKEN"


class StatusListNotFound(BacklotError):
    code = "STATUS_LIST_NOT_FOUND"


class StatusNotFound(BacklotError):
    code = "STATUS_NOT_FOUND"


class TypeInUse(BacklotError):
    code = "PRODUCTION_TYPE_IN_USE"


class StructureRuleViolation(BacklotError):
    code = "STRUCTURE_RULE_VIOLATION"


class StructureCycle(BacklotError):
    code = "STRUCTURE_CYCLE"


class StructureCrossProduction(BacklotError):
    code = "STRUCTURE_CROSS_PRODUCTION"


class StructureAssetHasParent(BacklotError):
    code = "STRUCTURE_ASSET_HAS_PARENT"


class EntityCodeTaken(BacklotError):
    code = "ENTITY_CODE_TAKEN"


class EntityInUse(BacklotError):
    code = "ENTITY_IN_USE"


class EntityNotFound(BacklotError):
    code = "ENTITY_NOT_FOUND"


class EntityTypeUnknown(BacklotError):
    code = "ENTITY_TYPE_UNKNOWN"


class TimingInvalid(BacklotError):
    code = "TIMING_INVALID"


class LinkDuplicate(BacklotError):
    code = "LINK_DUPLICATE"


class LinkNotFound(BacklotError):
    code = "LINK_NOT_FOUND"


class LinkInvalid(BacklotError):
    code = "LINK_INVALID"


class EntityTypeInUse(BacklotError):
    code = "ENTITY_TYPE_IN_USE"


class StructureRuleInUse(BacklotError):
    code = "STRUCTURE_RULE_IN_USE"


class StructureTemplateNotFound(BacklotError):
    code = "STRUCTURE_TEMPLATE_NOT_FOUND"


class WorkflowDefinitionImmutable(BacklotError):
    code = "WF_DEFINITION_IMMUTABLE"


class WorkflowDefinitionInvalid(BacklotError):
    code = "WF_DEFINITION_INVALID"


class WorkflowGuardError(BacklotError):
    """A guard predicate failed internally (not "the condition is false"): the transition is refused."""

    code = "WF_GUARD_ERROR"


class WorkflowGuardFailed(BacklotError):
    code = "WF_GUARD_FAILED"


class WorkflowTransitionNotAllowed(BacklotError):
    code = "WF_TRANSITION_NOT_ALLOWED"


class WorkflowCommentRequired(BacklotError):
    code = "WF_COMMENT_REQUIRED"


class WorkflowNoActiveDefinition(BacklotError):
    code = "WF_NO_ACTIVE_DEFINITION"


class HumanOnlyRefused(BacklotError):
    """A ``human_only`` transition was asked for on a channel other than the GUI's own user-gesture path (R5.12)."""

    code = "HUMAN_ONLY_REFUSED"


class WorkflowDefinitionNotFound(BacklotError):
    code = "WF_DEFINITION_NOT_FOUND"


class WorkflowMigrationUnmappedState(BacklotError):
    code = "WF_MIGRATION_UNMAPPED_STATE"


# ---- Task Management (G2-05 section 8)


class TaskNotFound(BacklotError):
    code = "TASK_NOT_FOUND"


class TaskTypeNotFound(BacklotError):
    code = "TASK_TYPE_NOT_FOUND"


class TaskCrossProduction(BacklotError):
    code = "TASK_CROSS_PRODUCTION"


class TaskTypeMismatch(BacklotError):
    code = "TASK_TYPE_MISMATCH"


class TaskSubtaskDepth(BacklotError):
    code = "TASK_SUBTASK_DEPTH"


class TaskDependencyCycle(BacklotError):
    code = "TASK_DEPENDENCY_CYCLE"


class TaskDatesInvalid(BacklotError):
    code = "TASK_DATES_INVALID"


class TaskInUse(BacklotError):
    code = "TASK_IN_USE"


class RecurrenceRuleInvalid(BacklotError):
    code = "RECURRENCE_RULE_INVALID"


class RecurrenceNotFound(BacklotError):
    code = "RECURRENCE_NOT_FOUND"


class CommentTooLong(BacklotError):
    code = "COMMENT_TOO_LONG"


class CommentNotFound(BacklotError):
    code = "COMMENT_NOT_FOUND"


class PersonNotFound(BacklotError):
    code = "PERSON_NOT_FOUND"


class PersonInUse(BacklotError):
    code = "PERSON_IN_USE"


class DashboardTileUnknown(BacklotError):
    code = "DASHBOARD_TILE_UNKNOWN"


class DashboardTileFailed(BacklotError):
    code = "DASHBOARD_TILE_FAILED"


class DashboardLayoutInvalid(BacklotError):
    code = "DASHBOARD_LAYOUT_INVALID"


class DashboardLayoutNotFound(BacklotError):
    code = "DASHBOARD_LAYOUT_NOT_FOUND"


class SearchQueryInvalid(BacklotError):
    code = "SEARCH_QUERY_INVALID"


class SearchFieldUnknown(BacklotError):
    code = "SEARCH_FIELD_UNKNOWN"


class SearchOperatorInvalid(BacklotError):
    code = "SEARCH_OPERATOR_INVALID"


class SearchFilterTooComplex(BacklotError):
    code = "SEARCH_FILTER_TOO_COMPLEX"


class SearchTimeout(BacklotError):
    code = "SEARCH_TIMEOUT"


class SearchTypeUnknown(BacklotError):
    code = "SEARCH_TYPE_UNKNOWN"


class SavedSearchNotFound(BacklotError):
    code = "SAVED_SEARCH_NOT_FOUND"


class StoryNotFound(BacklotError):
    code = "STORY_NOT_FOUND"


class StoryCodeTaken(BacklotError):
    code = "STORY_CODE_TAKEN"


class RundownNotFound(BacklotError):
    code = "RUNDOWN_NOT_FOUND"


class RundownCodeTaken(BacklotError):
    code = "RUNDOWN_CODE_TAKEN"


class RundownBlockNotFound(BacklotError):
    code = "RUNDOWN_BLOCK_NOT_FOUND"


class RundownItemNotFound(BacklotError):
    code = "RUNDOWN_ITEM_NOT_FOUND"


class RundownPositionInvalid(BacklotError):
    code = "RUNDOWN_POSITION_INVALID"


class RundownDurationInvalid(BacklotError):
    code = "RUNDOWN_DURATION_INVALID"


class RundownDurationOverflow(BacklotError):
    code = "RUNDOWN_DURATION_OVERFLOW"


class RundownArchived(BacklotError):
    code = "RUNDOWN_ARCHIVED"


class StoryLinkInvalid(BacklotError):
    code = "STORY_LINK_INVALID"


class StoryLinkDuplicate(BacklotError):
    code = "STORY_LINK_DUPLICATE"


class RundownLinkKindUnavailable(BacklotError):
    code = "RUNDOWN_LINK_KIND_UNAVAILABLE"


class StoryVersionNotFound(BacklotError):
    code = "STORY_VERSION_NOT_FOUND"


class RundownCrossProduction(BacklotError):
    code = "RUNDOWN_CROSS_PRODUCTION"


class RundownBlockMismatch(BacklotError):
    code = "RUNDOWN_BLOCK_MISMATCH"


class StoryVersionImmutable(BacklotError):
    code = "STORY_VERSION_IMMUTABLE"
class ResourceNotFound(BacklotError):
    code = "RESOURCE_NOT_FOUND"


class ResourcePersonInUse(BacklotError):
    code = "RESOURCE_PERSON_IN_USE"


class ResourceCalendarInvalid(BacklotError):
    code = "RESOURCE_CALENDAR_INVALID"


class CalendarExceptionInvalid(BacklotError):
    code = "CALENDAR_EXCEPTION_INVALID"


class CalendarNotFound(BacklotError):
    code = "CALENDAR_NOT_FOUND"


class TeamNotFound(BacklotError):
    code = "TEAM_NOT_FOUND"


class TeamMemberNotFound(BacklotError):
    code = "TEAM_MEMBER_NOT_FOUND"


class ResourceRangeTooLarge(BacklotError):
    code = "RESOURCE_RANGE_TOO_LARGE"


class ScheduleNoDates(BacklotError):
    code = "SCHEDULE_NO_DATES"


class ScheduleShiftBlocked(BacklotError):
    code = "SCHEDULE_SHIFT_BLOCKED"


class CalendarNoWorkDay(BacklotError):
    code = "CALENDAR_NO_WORK_DAY"


class CalendarHolidaysUnavailable(BacklotError):
    code = "CALENDAR_HOLIDAYS_UNAVAILABLE"


class CalendarCountryUnknown(BacklotError):
    code = "CALENDAR_COUNTRY_UNKNOWN"


class ScheduleScenarioNotFound(BacklotError):
    code = "SCHEDULE_SCENARIO_NOT_FOUND"


class ScheduleScenarioNotOpen(BacklotError):
    code = "SCHEDULE_SCENARIO_NOT_OPEN"


class ScheduleScenarioStale(BacklotError):
    code = "SCHEDULE_SCENARIO_STALE"


# ---- TimeTracker (16th step, G2-16 section 6)
class TimeEntryInvalid(BacklotError):
    code = "TIME_ENTRY_INVALID"


class TimeEntryTooShort(BacklotError):
    code = "TIME_ENTRY_TOO_SHORT"


class TimeEntryOverlap(BacklotError):
    code = "TIME_ENTRY_OVERLAP"  # a warning: the entry is saved only with ``confirm_overlap``


class TimeEntryNotFound(BacklotError):
    code = "TIME_ENTRY_NOT_FOUND"


class TimeTaskRetired(BacklotError):
    code = "TIME_TASK_RETIRED"


class TimeTimerRunning(BacklotError):
    code = "TIME_TIMER_RUNNING"


class TimeTimerStale(BacklotError):
    code = "TIME_TIMER_STALE"


class TimeTimerNotFound(BacklotError):
    code = "TIME_TIMER_NOT_FOUND"


class TimeTimesheetLocked(BacklotError):
    code = "TIME_TIMESHEET_LOCKED"


class TimeTimesheetNotFound(BacklotError):
    code = "TIME_TIMESHEET_NOT_FOUND"


class TimeCorrectionInvalid(BacklotError):
    code = "TIME_CORRECTION_INVALID"


class TimeCategoryNotFound(BacklotError):
    code = "TIME_CATEGORY_NOT_FOUND"


class TimeReportRangeTooLarge(BacklotError):
    code = "TIME_REPORT_RANGE_TOO_LARGE"


class TimeExportFailed(BacklotError):
    code = "TIME_EXPORT_FAILED"


class CalendarEventNotFound(BacklotError):
    code = "CALENDAR_EVENT_NOT_FOUND"


class CalendarEventInvalid(BacklotError):
    code = "CALENDAR_EVENT_INVALID"


class CalendarTimezoneUnknown(BacklotError):
    code = "CALENDAR_TIMEZONE_UNKNOWN"


class CalendarLinkKindUnknown(BacklotError):
    code = "CALENDAR_LINK_KIND_UNKNOWN"


class CalendarOccurrenceNotFound(BacklotError):
    code = "CALENDAR_OCCURRENCE_NOT_FOUND"


class CalendarRangeTooLarge(BacklotError):
    code = "CALENDAR_RANGE_TOO_LARGE"


class CalendarLayerFailed(BacklotError):
    code = "CALENDAR_LAYER_FAILED"


class ShootingDayExists(BacklotError):
    code = "SHOOTING_DAY_EXISTS"


class ShootingDayInvalid(BacklotError):
    code = "SHOOTING_DAY_INVALID"
