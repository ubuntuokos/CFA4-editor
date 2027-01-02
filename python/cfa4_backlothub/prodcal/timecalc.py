"""Local time, zones and recurrence of a calendar event (G2-17 sections 4.1, 4.3): the one place that expands a rule.

An event is stored as a local wall-clock start and end in its own IANA zone. The recurrence runs on those naive local times, and only
then each occurrence is turned into UTC (``zoneinfo``), so a weekly 9:00 stays 9:00 after a change of summer time. A local time that
does not exist (the skipped hour) moves to the next existing time; an ambiguous one (the repeated hour) takes its first occurrence.

SPDX-License-Identifier: GPL-3.0-or-later
"""

from __future__ import annotations

from collections.abc import Iterator, Mapping, Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime, time, timedelta
from typing import Any
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

from dateutil.rrule import rrulestr

from ..errors import CalendarEventInvalid, CalendarTimezoneUnknown, RecurrenceRuleInvalid
from ..task.recurrence import _check_possible

YEAR_RANGE = (2000, 2200)
OCCURRENCE_LIMIT = 2000  # per event and query (G2-17 4.3); reaching it truncates and says so
_SCAN_LIMIT = 60_000  # rule steps per query: an endless rule far from the window stops here, not in a timeout
_ALLOWED_KEYS = frozenset({"FREQ", "INTERVAL", "COUNT", "UNTIL", "BYDAY", "BYMONTHDAY", "BYMONTH", "BYSETPOS", "WKST"})
_FREQS = frozenset({"DAILY", "WEEKLY", "MONTHLY", "YEARLY"})
_MOVE_DAYS = 7  # a modified occurrence stays within a week of the original, so a window query finds it


def zone(name: Any) -> ZoneInfo:
    """The IANA zone ``name``; ``CALENDAR_TIMEZONE_UNKNOWN`` for anything else."""
    if not isinstance(name, str) or not name.strip() or len(name) > 64 or name.startswith(("/", ".")) or ".." in name:
        raise CalendarTimezoneUnknown("the time zone must be an IANA name such as Europe/Budapest")
    try:
        return ZoneInfo(name)
    except (ZoneInfoNotFoundError, ValueError, OSError):
        raise CalendarTimezoneUnknown(f"unknown time zone {name!r}") from None


def to_utc(local: datetime, tz: ZoneInfo) -> datetime:
    """The UTC instant of a naive local time. ``fold=0`` takes the first of an ambiguous time and moves a skipped time forward."""
    return local.replace(tzinfo=tz, fold=0).astimezone(UTC)


def from_utc(instant: datetime, tz: ZoneInfo) -> datetime:
    """The naive local wall-clock time of a UTC instant in ``tz``."""
    return instant.astimezone(tz).replace(tzinfo=None)


def parse_local(name: str, value: Any, *, all_day: bool) -> datetime:
    """A naive local time from ``YYYY-MM-DDTHH:MM[:SS]`` (or a date for an all-day event); a given offset is refused."""
    if isinstance(value, datetime):
        parsed = value
    elif isinstance(value, date) and all_day:
        parsed = datetime.combine(value, time.min)
    elif isinstance(value, str):
        try:
            parsed = datetime.fromisoformat(value.strip())
        except ValueError:
            raise CalendarEventInvalid(f"{name} must be a local time (YYYY-MM-DDTHH:MM)") from None
    else:
        raise CalendarEventInvalid(f"{name} must be a local time (YYYY-MM-DDTHH:MM)")
    if parsed.tzinfo is not None:
        raise CalendarEventInvalid(f"{name} is a local time in the event's zone: give it without an offset")
    if not YEAR_RANGE[0] <= parsed.year <= YEAR_RANGE[1]:
        raise CalendarEventInvalid(f"{name} must be in the years {YEAR_RANGE[0]}..{YEAR_RANGE[1]}")
    return parsed.replace(microsecond=0)


def parse_rule(rule: Any, start_local: datetime) -> Any:
    """The dateutil rule (on local time) of the closed RRULE subset; ``RECURRENCE_RULE_INVALID`` for anything else.

    ``UNTIL`` is a local date or date-time (no ``Z``): it ends the series on that day, inclusive.
    """
    if not isinstance(rule, str) or not rule.strip() or len(rule) > 500 or "\n" in rule or "\r" in rule:
        raise RecurrenceRuleInvalid("the rule is empty or too long")
    parts: dict[str, str] = {}
    for item in rule.strip().split(";"):
        key, sep, value = item.partition("=")
        key = key.strip().upper()
        if not sep or not value.strip() or key not in _ALLOWED_KEYS or key in parts:
            raise RecurrenceRuleInvalid(f"unsupported or repeated part {key or item!r}; allowed: {', '.join(sorted(_ALLOWED_KEYS))}")
        parts[key] = value.strip().upper()
    if parts.get("FREQ") not in _FREQS:
        raise RecurrenceRuleInvalid("FREQ must be DAILY, WEEKLY, MONTHLY or YEARLY")
    if "COUNT" in parts and "UNTIL" in parts:
        raise RecurrenceRuleInvalid("give COUNT or UNTIL, not both")
    for key, high in (("INTERVAL", 1000), ("COUNT", 10_000)):
        if key in parts and not (parts[key].isdigit() and 1 <= int(parts[key]) <= high):
            raise RecurrenceRuleInvalid(f"{key} must be 1..{high}")
    _check_possible(parts)
    if "UNTIL" in parts:
        raw = parts["UNTIL"]
        try:
            until = datetime.strptime(raw, "%Y%m%d" if len(raw) == 8 else "%Y%m%dT%H%M%S")
        except ValueError:
            raise RecurrenceRuleInvalid("UNTIL must be a local date (YYYYMMDD) or date-time (YYYYMMDDTHHMMSS), without Z") from None
        if len(raw) == 8:
            until = until + timedelta(days=1) - timedelta(seconds=1)
        parts["UNTIL"] = until.strftime("%Y%m%dT%H%M%S")
    try:
        rule_obj = rrulestr(";".join(f"{k}={v}" for k, v in parts.items()), dtstart=start_local, cache=False)
        if rule_obj.after(start_local - timedelta(seconds=1), inc=True) is None:
            raise RecurrenceRuleInvalid("the rule never produces an occurrence")
    except RecurrenceRuleInvalid:
        raise
    except (ValueError, TypeError, KeyError, AttributeError, OverflowError) as exc:
        raise RecurrenceRuleInvalid(str(exc)[:200] or type(exc).__name__) from exc
    return rule_obj


def with_until(rule: str, before_local: datetime) -> str:
    """``rule`` ended just before ``before_local`` (the split of a series, G2-17 4.3): COUNT and UNTIL are replaced."""
    kept = [p for p in rule.strip().split(";") if p.split("=", 1)[0].strip().upper() not in ("COUNT", "UNTIL")]
    kept.append("UNTIL=" + (before_local - timedelta(seconds=1)).strftime("%Y%m%dT%H%M%S"))
    return ";".join(kept)


@dataclass(frozen=True)
class Occurrence:
    occurrence_local: datetime  # the original start: the key of an override
    start_local: datetime
    end_local: datetime
    start_utc: datetime
    end_utc: datetime
    title: str | None = None  # an override's own text; None = the event's
    location_text: str | None = None
    modified: bool = False


def _iterate(rule: str | None, start_local: datetime) -> Iterator[datetime]:
    if rule is None:
        yield start_local
        return
    yield from parse_rule(rule, start_local)


def occurrences(
    *,
    start_local: datetime,
    end_local: datetime,
    tz_name: str,
    rule: str | None,
    overrides: Mapping[datetime, Mapping[str, Any]] | None,
    lo_utc: datetime,
    hi_utc: datetime,
    limit: int = OCCURRENCE_LIMIT,
) -> tuple[list[Occurrence], bool]:
    """The occurrences that touch ``[lo_utc, hi_utc)`` and whether the list was cut at ``limit`` (or the scan limit).

    A cancelled occurrence is left out, a modified one carries its own times. Bounds are UTC instants.
    """
    tz = zone(tz_name)
    overrides = overrides or {}
    length = end_local - start_local
    out: list[Occurrence] = []
    steps = 0
    truncated = False
    horizon = hi_utc + timedelta(days=_MOVE_DAYS)
    for original in _iterate(rule, start_local):
        steps += 1
        if steps > _SCAN_LIMIT:
            truncated = True
            break
        original_utc = to_utc(original, tz)
        if original_utc > horizon:
            break
        over = overrides.get(original)
        if over is not None and over.get("kind") == "cancelled":
            continue
        s_local = over["start_local"] if over is not None and over.get("start_local") is not None else original
        e_local = over["end_local"] if over is not None and over.get("end_local") is not None else s_local + length
        if over is not None and over.get("start_local") is not None and over.get("end_local") is None:
            e_local = s_local + length
        if e_local <= s_local:
            continue
        s_utc, e_utc = to_utc(s_local, tz), to_utc(e_local, tz)
        if e_utc <= lo_utc or s_utc >= hi_utc:
            continue
        if len(out) >= limit:
            truncated = True
            break
        out.append(
            Occurrence(
                original, s_local, e_local, s_utc, e_utc,
                title=None if over is None else over.get("title"),
                location_text=None if over is None else over.get("location_text"),
                modified=over is not None,
            )
        )  # fmt: skip
    return out, truncated


def is_occurrence(start_local: datetime, rule: str | None, candidate: datetime) -> bool:
    """Whether ``candidate`` is one of the series' own (un-moved) local start times."""
    if rule is None:
        return candidate == start_local
    if candidate < start_local:
        return False
    steps = 0
    for original in _iterate(rule, start_local):
        steps += 1
        if original == candidate:
            return True
        if original > candidate or steps > _SCAN_LIMIT:
            return False
    return False


def check_move(original: datetime, new_start: datetime) -> None:
    if abs(new_start - original) > timedelta(days=_MOVE_DAYS):
        raise CalendarEventInvalid(f"one occurrence can be moved by at most {_MOVE_DAYS} days; edit the series instead")


def utc_bounds(start_local: datetime, end_local: datetime, tz_name: str, rule: str | None) -> tuple[datetime, datetime | None]:
    """``(first_start_utc, last_end_utc)``; the last is ``None`` for an endless series (or one too long to scan)."""
    tz = zone(tz_name)
    first = to_utc(start_local, tz)
    if rule is None:
        return first, to_utc(end_local, tz)
    length = end_local - start_local
    last: datetime | None = None
    steps = 0
    for original in parse_rule(rule, start_local):
        steps += 1
        if steps > 5000:
            return first, None
        last = original
    if last is None:
        return first, None
    return first, to_utc(last + length, tz)


def days_of(occ_start: datetime, occ_end: datetime) -> Sequence[date]:
    """The local calendar days an occurrence touches (its end is exclusive)."""
    last = (occ_end - timedelta(seconds=1)).date()
    day = occ_start.date()
    out: list[date] = []
    while day <= last and len(out) < 400:
        out.append(day)
        day += timedelta(days=1)
    return out
