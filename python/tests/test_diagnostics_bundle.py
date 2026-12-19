"""The diagnostics bundle of Settings ▸ System ▸ Logs and Diagnostics (CFA4-SETTINGS-PAGES-001 §8, P7).

Plain Python: no Qt, no engine. The bundle holds the recent engine and crash logs and the reports,
with the home folder written ``~``, within its size limit, and nothing else."""

from __future__ import annotations

import json
import os
import zipfile
from pathlib import Path
from typing import Any

from cfa4_qt import diagnostics_bundle as db

NOW = 1_800_000_000.0
DAY = 86_400


def make_logs(data_dir: Path) -> None:
    logs = data_dir / "Logs"
    logs.mkdir(parents=True)
    files = {"engine-2026-12-19.log": (0, "engine today in /home/ann/films\n"), "engine-2026-12-01.log": (20, "too old\n"),
             "crash-20_000.log": (2, "traceback\n"), "cfa4.log": (0, "the egui app's log\n"), "notes.txt": (0, "x")}
    for name, (age_days, text) in files.items():
        p = logs / name
        p.write_text(text, encoding="utf-8")
        os.utime(p, (NOW - age_days * DAY, NOW - age_days * DAY))


REPORTS: dict[str, Any] = {"hardware.inventory": {"devices": []}, "media.backends": {"backends": []}, "versions": {"engine": "0.10.0"},
                           "preferences": {"locations": {"temp": "/home/ann/tmp"}}}


def test_the_bundle_holds_recent_engine_and_crash_logs_and_the_reports(tmp_path: Path) -> None:
    make_logs(tmp_path / "data")
    out = tmp_path / "b.zip"
    r = db.build(out, tmp_path / "data", REPORTS, "/home/ann", NOW)
    with zipfile.ZipFile(out) as z:
        names = set(z.namelist())
        assert names == {"logs/engine-2026-12-19.log", "logs/crash-20_000.log", "hardware.inventory.json", "media.backends.json",
                         "versions.json", "preferences.json", "README.txt"}, names
        assert z.read("logs/engine-2026-12-19.log").decode() == "engine today in ~/films\n"
        assert json.loads(z.read("preferences.json"))["locations"]["temp"] == "~/tmp"
        assert "/home/ann" not in "".join(z.read(n).decode() for n in z.namelist())
    assert r["leftOut"] == [] and set(r["files"]) == names


def test_the_size_limit_leaves_out_the_oldest_logs_and_says_so(tmp_path: Path) -> None:
    data = tmp_path / "data"
    logs = data / "Logs"
    logs.mkdir(parents=True)
    for i, name in enumerate(["engine-a.log", "engine-b.log", "engine-c.log"]):  # a is the oldest
        p = logs / name
        p.write_text("x" * 400, encoding="utf-8")
        os.utime(p, (NOW - (3 - i) * 3600, NOW - (3 - i) * 3600))
    r = db.build(tmp_path / "b.zip", data, REPORTS, None, NOW, max_bytes=900)
    assert r["leftOut"] == ["engine-a.log"]
    with zipfile.ZipFile(tmp_path / "b.zip") as z:
        assert "logs/engine-a.log" not in z.namelist() and "logs/engine-c.log" in z.namelist()
        assert "engine-a.log" in z.read("README.txt").decode()


def test_missing_reports_and_no_data_folder_are_not_errors(tmp_path: Path) -> None:
    r = db.build(tmp_path / "b.zip", None, {"versions": {"engine": "1"}}, "/", NOW)
    assert "versions.json" in r["files"] and "preferences.json" not in r["files"]
    with zipfile.ZipFile(tmp_path / "b.zip") as z:
        readme = z.read("README.txt").decode()
        assert "preferences.json" in readme and "Not available" in readme


def test_the_home_folder_is_only_replaced_when_it_means_something() -> None:
    assert db.redact("/home/ann/x", "/home/ann") == "~/x"
    assert db.redact("/home/ann/x", "/") == "/home/ann/x"
    assert db.redact("/home/ann/x", None) == "/home/ann/x"
    assert db.redact("/home/ann/x", "/home/ann/") == "~/x"


class Engine:
    def __init__(self, fail: frozenset[str] = frozenset()) -> None:
        self.fail = fail

    def _answer(self, method: str, on_reply: Any, on_error: Any) -> int:
        if method in self.fail:
            on_error("down")
        else:
            on_reply({"app.versions": {"engine": "0.10.0"}, "prefs.get": {"values": {"a": 1}}}.get(method, {"method": method}), None)
        return 1

    def call(self, method: str, params: Any = None, on_reply: Any = None, on_error: Any = None) -> int:
        return self._answer(method, on_reply, on_error)

    execute = call


def test_collect_gathers_the_reports_and_survives_a_failing_one() -> None:
    got: list[dict[str, Any]] = []
    db.collect(Engine(), got.append, "1.2.3", {"qt": "6.12", "python": "3.12"})
    assert len(got) == 1
    r = got[0]
    assert r["versions"] == {"editor": "1.2.3", "qt": "6.12", "python": "3.12", "engine": "0.10.0"}
    assert r["preferences"] == {"a": 1} and r["hardware.inventory"] == {"method": "hardware.inventory"}
    got.clear()
    db.collect(Engine(frozenset({"hardware.inventory", "prefs.get"})), got.append, "1", {})
    assert len(got) == 1 and "hardware.inventory" not in got[0] and "preferences" not in got[0] and "media.backends" in got[0]
