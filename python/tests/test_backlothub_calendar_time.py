"""BacklotHub step 17 (G2-17 4.1, 4.3, 11): local time, zones, the recurrence and its limits. No database."""

from __future__ import annotations

import random
from datetime import UTC, date, datetime, timedelta

import pytest

from cfa4_backlothub.errors import CalendarEventInvalid, CalendarTimezoneUnknown, RecurrenceRuleInvalid
from cfa4_backlothub.prodcal import timecalc as tc

BP = "Europe/Budapest"
NY = "America/New_York"


def occ(start: datetime, end: datetime, tz: str, rule: str | None, lo: datetime, hi: datetime, overrides: dict[datetime, dict[str, object]] | None = None, limit: int = tc.OCCURRENCE_LIMIT) -> tuple[list[tc.Occurrence], bool]:
    return tc.occurrences(start_local=start, end_local=end, tz_name=tz, rule=rule, overrides=overrides, lo_utc=lo, hi_utc=hi, limit=limit)


def utc(year: int, month: int, day: int, hour: int = 0, minute: int = 0) -> datetime:
    return datetime(year, month, day, hour, minute, tzinfo=UTC)


def test_weekly_nine_o_clock_stays_nine_across_both_clock_changes() -> None:
    start, end = datetime(2027, 3, 15, 9, 0), datetime(2027, 3, 15, 10, 0)  # Monday, before the change
    found, cut = occ(start, end, BP, "FREQ=WEEKLY", utc(2027, 3, 1), utc(2027, 11, 15))
    assert not cut
    assert all(o.start_local.hour == 9 and o.start_local.weekday() == 0 for o in found)
    hours = {o.start_utc.hour for o in found}
    assert hours == {8, 7}  # UTC+1 in winter, UTC+2 in summer: the local hour is the fixed part
    assert found[0].start_utc == utc(2027, 3, 15, 8) and found[-1].start_utc.hour == 8


def test_last_friday_of_every_month() -> None:
    found, _ = occ(datetime(2027, 1, 29, 16, 0), datetime(2027, 1, 29, 17, 0), BP, "FREQ=MONTHLY;BYDAY=FR;BYSETPOS=-1", utc(2027, 1, 1), utc(2027, 13 - 1, 31))
    assert [o.start_local.date() for o in found][:4] == [date(2027, 1, 29), date(2027, 2, 26), date(2027, 3, 26), date(2027, 4, 30)]


def test_a_skipped_local_time_moves_forward_and_a_repeated_one_takes_its_first() -> None:
    tz = tc.zone(BP)
    gap = tc.to_utc(datetime(2027, 3, 28, 2, 30), tz)  # 02:00..03:00 does not exist on 2027-03-28
    assert gap == utc(2027, 3, 28, 1, 30)  # = 03:30 local summer time: the next existing time
    assert tc.from_utc(gap, tz) == datetime(2027, 3, 28, 3, 30)
    twice = tc.to_utc(datetime(2027, 10, 31, 2, 30), tz)  # 02:00..03:00 happens twice
    assert twice == utc(2027, 10, 31, 0, 30)  # the first one (still summer time)


def test_an_all_day_event_on_a_change_day_has_no_utc_conversion_in_its_dates() -> None:
    found, _ = occ(datetime(2027, 3, 28), datetime(2027, 3, 29), BP, None, utc(2027, 3, 27), utc(2027, 3, 30))
    (o,) = found
    assert (o.start_local, o.end_local) == (datetime(2027, 3, 28), datetime(2027, 3, 29))
    assert o.end_utc - o.start_utc == timedelta(hours=23)  # a 23 hour civil day, still one calendar day
    assert tc.days_of(o.start_local, o.end_local) == [date(2027, 3, 28)]


def test_an_event_in_a_foreign_zone_keeps_its_own_local_time() -> None:
    found, _ = occ(datetime(2027, 7, 1, 9, 0), datetime(2027, 7, 1, 10, 0), NY, None, utc(2027, 7, 1), utc(2027, 7, 2))
    (o,) = found
    assert o.start_utc == utc(2027, 7, 1, 13) and o.start_local.hour == 9


def test_cancelled_and_modified_occurrences() -> None:
    start, end = datetime(2027, 5, 3, 9), datetime(2027, 5, 3, 10)
    over: dict[datetime, dict[str, object]] = {
        datetime(2027, 5, 10, 9): {"kind": "cancelled"},
        datetime(2027, 5, 17, 9): {"kind": "modified", "title": "Moved", "location_text": "B", "start_local": datetime(2027, 5, 18, 14), "end_local": None},
    }
    found, _ = occ(start, end, BP, "FREQ=WEEKLY;COUNT=4", utc(2027, 5, 1), utc(2027, 6, 30), over)
    assert [o.occurrence_local.day for o in found] == [3, 17, 24]
    moved = found[1]
    assert (moved.start_local, moved.end_local, moved.title, moved.modified) == (datetime(2027, 5, 18, 14), datetime(2027, 5, 18, 15), "Moved", True)


def test_count_until_and_endless_rules() -> None:
    start, end = datetime(2027, 1, 4, 9), datetime(2027, 1, 4, 10)
    assert len(occ(start, end, BP, "FREQ=DAILY;COUNT=5", utc(2027, 1, 1), utc(2028, 1, 1))[0]) == 5
    until, _ = occ(start, end, BP, "FREQ=DAILY;UNTIL=20270106", utc(2027, 1, 1), utc(2028, 1, 1))
    assert [o.start_local.day for o in until] == [4, 5, 6]  # a date UNTIL is the whole day, inclusive
    endless, cut = occ(start, end, BP, "FREQ=DAILY", utc(2027, 1, 1), utc(2037, 1, 1), limit=100)
    assert len(endless) == 100 and cut  # the limit truncates and says so, it does not time out


def test_an_endless_rule_far_from_the_window_is_cut_by_the_scan_limit() -> None:
    found, cut = occ(datetime(2001, 1, 1, 9), datetime(2001, 1, 1, 10), BP, "FREQ=DAILY", utc(2190, 1, 1), utc(2190, 1, 2))
    assert cut and found == []  # 60 000 steps are about 164 years of days: the scan stops instead of running on


@pytest.mark.parametrize("rule", ["", "FREQ=HOURLY", "FREQ=DAILY;BYHOUR=3", "FREQ=DAILY;COUNT=2;UNTIL=20270101", "FREQ=DAILY;UNTIL=20270101T000000Z", "FREQ=WEEKLY;INTERVAL=0",
                                  "FREQ=DAILY;FREQ=WEEKLY", "FREQ=MONTHLY;BYMONTHDAY=31;BYMONTH=2", "FREQ=DAILY;UNTIL=20200101", "x" * 600, "FREQ=DAILY\nCOUNT=2"])
def test_a_bad_rule_is_refused(rule: str) -> None:
    with pytest.raises(RecurrenceRuleInvalid):
        tc.parse_rule(rule, datetime(2027, 1, 4, 9))


@pytest.mark.parametrize("name", ["", "Mars/Olympus", "../etc/passwd", "/etc/localtime", "Europe/Budapest\x00", "x" * 100, 5, None])
def test_an_unknown_zone_is_a_handled_error(name: object) -> None:
    with pytest.raises(CalendarTimezoneUnknown):
        tc.zone(name)


@pytest.mark.parametrize("value", ["2027-01-01T09:00+01:00", "2027-01-01T09:00Z", "soon", "1999-12-31T00:00", "2300-01-01T00:00", "", None, 5])
def test_a_local_time_has_no_offset_and_is_in_range(value: object) -> None:
    with pytest.raises(CalendarEventInvalid):
        tc.parse_local("start_local", value, all_day=False)


def test_the_utc_prefilter_agrees_with_the_raw_expansion_on_random_rules_and_windows() -> None:
    rng = random.Random(17)
    rules = ["FREQ=DAILY;INTERVAL=3", "FREQ=WEEKLY;BYDAY=MO,WE", "FREQ=MONTHLY;BYMONTHDAY=15", "FREQ=MONTHLY;BYDAY=FR;BYSETPOS=-1", "FREQ=YEARLY", "FREQ=DAILY;COUNT=40", "FREQ=WEEKLY;UNTIL=20270901"]
    for _ in range(60):
        start = datetime(2027, rng.randint(1, 12), rng.randint(1, 28), rng.randint(0, 23), rng.choice((0, 30)))
        length = timedelta(minutes=rng.choice((30, 60, 600)))
        rule, tz = rng.choice(rules), rng.choice((BP, NY, "UTC", "Asia/Tokyo"))
        if rule.endswith("20270901") and start.month > 8:
            start = start.replace(month=rng.randint(1, 8))
        first, last = tc.utc_bounds(start, start + length, tz, rule)
        lo = utc(2027, rng.randint(1, 12), rng.randint(1, 28))
        hi = lo + timedelta(days=rng.choice((1, 7, 40)))
        found, _ = occ(start, start + length, tz, rule, lo, hi)
        raw = [o for o in tc.parse_rule(rule, start) if True]
        zone = tc.zone(tz)
        expect = [o for o in raw if tc.to_utc(o + length, zone) > lo and tc.to_utc(o, zone) < hi] if len(raw) < 4000 else None
        if expect is not None:
            assert [o.occurrence_local for o in found] == expect
        assert first <= (found[0].start_utc if found else first + timedelta(days=36500))  # the bounds never hide an occurrence
        if last is not None and found:
            assert found[-1].end_utc <= last


def test_only_a_real_occurrence_can_be_changed_and_a_move_is_bounded() -> None:
    start = datetime(2027, 5, 3, 9)
    assert tc.is_occurrence(start, "FREQ=WEEKLY", datetime(2027, 5, 10, 9))
    assert not tc.is_occurrence(start, "FREQ=WEEKLY", datetime(2027, 5, 11, 9))
    assert not tc.is_occurrence(start, "FREQ=WEEKLY", datetime(2027, 4, 26, 9))
    assert tc.is_occurrence(start, None, start) and not tc.is_occurrence(start, None, start + timedelta(days=1))
    with pytest.raises(CalendarEventInvalid):
        tc.check_move(start, start + timedelta(days=8))


def test_with_until_ends_a_series_just_before_a_day() -> None:
    assert tc.with_until("FREQ=WEEKLY;COUNT=10;BYDAY=MO", datetime(2027, 6, 7, 9)) == "FREQ=WEEKLY;BYDAY=MO;UNTIL=20270607T085959"
