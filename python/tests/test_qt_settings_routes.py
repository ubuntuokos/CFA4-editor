"""The Routes page (CFA4-ACCEL-G5-REMAINING-001, R1/a): the parser, and the page from fixture JSON."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6 import QtWidgets  # noqa: E402

from cfa4_qt.panels.settings import MENU, PreferencesDialog  # noqa: E402
from cfa4_qt.route_report import Passed, Routes  # noqa: E402
from test_qt_settings_hardware import StubEngine  # noqa: E402

STATS = {
    "route": {
        "chains": [
            {
                "task": "video.encode.h264",
                "routes": [{"backend": "nvenc", "device": "gpu:renderd129"}, {"backend": "software", "device": "cpu"}],
                "declined": [
                    {"backend": "vaapi", "device": None, "reason": {"kind": "not_implemented"}},
                    {"backend": "ffmpeg", "device": "cpu", "reason": {"kind": "declined", "why": "no encoder"}},
                ],
            },
            {
                "task": "display.composite",
                "routes": [{"backend": "cpu-compositor", "device": "cpu"}],
                "declined": [{"backend": "wgpu", "device": "gpu:renderd128", "reason": {"kind": "not_preferred"}}],
            },
            {
                "task": "ai.speech.whisper",
                "routes": [{"backend": "candle-cpu", "device": "cpu"}],
                "declined": [
                    {
                        "backend": "burn-cuda",
                        "device": "gpu:0",
                        "reason": {"kind": "not_enough_memory", "need_mb": 2048, "free_mb": 512},
                    }
                ],
            },
        ]
    }
}


class RoutesEngine(StubEngine):
    def __init__(self, stats: Any) -> None:
        super().__init__()
        self.stats = stats

    def call(
        self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        if method == "perf.stats":
            self.sent.append((method, params or {}))
            if isinstance(self.stats, str):
                on_error(self.stats)
            else:
                on_reply(self.stats, None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    QtWidgets.QApplication.sendPostedEvents(None, 52)
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def test_the_parser_reads_the_chains_in_order() -> None:
    routes = Routes.parse(STATS)
    assert [c.task for c in routes.chains] == ["ai.speech.whisper", "display.composite", "video.encode.h264"]
    h264 = routes.chains[2]
    assert h264.runs_on is not None and (h264.runs_on.backend, h264.runs_on.device) == ("nvenc", "gpu:renderd129")
    assert [r.backend for r in h264.fallback] == ["software"]
    assert routes.chains[1].cpu_only and not h264.cpu_only
    assert routes.chains[0].passed[0].text() == "not enough free video memory (512 MB free, 2048 MB needed)"


@pytest.mark.parametrize(
    "raw",
    [
        None,
        5,
        "x",
        [],
        {},
        {"route": None},
        {"route": {"chains": "no"}},
        {"route": {"chains": [None, 3, {"task": 4}, {"task": "t", "routes": "x", "declined": [1, {"backend": 2}]}]}},
    ],
)
def test_the_parser_never_raises_on_odd_answers(raw: Any) -> None:
    Routes.parse(raw)


def test_the_parser_bounds_hostile_answers() -> None:
    many = {
        "route": {
            "chains": [{"task": f"t{i}", "routes": [{"backend": "b", "device": "d"}] * 10_000} for i in range(10_000)]
        }
    }
    routes = Routes.parse(many)
    assert len(routes.chains) <= 256 and all(len(c.routes) <= 64 for c in routes.chains)
    huge = Passed("b", "d", "not_enough_memory", free_mb=2**200)
    assert "MB free" in huge.text()


def test_an_unknown_reason_code_is_shown_not_hidden() -> None:
    assert Passed("b", "d", "brand_new_reason").text() == "brand_new_reason"
    assert Passed("b", "d", "").text() == "unknown reason"


def test_the_menu_lists_the_routes_page() -> None:
    assert ("routes", "Routes…") in MENU


def test_the_routes_page_lists_every_job(app: Any) -> None:
    eng = RoutesEngine(STATS)
    d = PreferencesDialog(None, eng, "routes")
    assert ("perf.stats", {}) in eng.sent
    table = find(d, QtWidgets.QTableWidget, "settings.routes.table")
    rows = {table.item(r, 0).text(): [table.item(r, c).text() for c in (1, 2, 3)] for r in range(table.rowCount())}
    assert rows["H.264 encoding"][0] == "nvenc @ gpu:renderd129"
    assert rows["H.264 encoding"][1] == "software @ cpu"
    assert "vaapi: not implemented yet" in rows["H.264 encoding"][2]
    assert rows["Preview and compositing"][0].endswith("CPU only")
    assert not d.reset_button.isEnabled()
    d.close()


def test_the_routes_page_says_so_when_nothing_was_routed_or_the_engine_fails(app: Any) -> None:
    d = PreferencesDialog(None, RoutesEngine({"route": {"chains": []}}), "routes")
    assert "No routing decision" in find(d, QtWidgets.QLabel, "settings.routes.status").text()
    d.close()
    d = PreferencesDialog(None, RoutesEngine("boom"), "routes")
    assert find(d, QtWidgets.QLabel, "settings.routes.status").text() == "Could not read the routes: boom"
    d.close()
