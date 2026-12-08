"""Headphone monitor preferences become the `monitor` field of `audio.render` (B-04)."""

from __future__ import annotations

from cfa4_qt.panels.monitor import headphone_monitor_params


def test_speakers_sends_no_monitor_field() -> None:
    assert headphone_monitor_params({"monitorMode": "speakers"}) is None
    assert headphone_monitor_params({}) is None


def test_binaural_maps_prefs_to_render_params() -> None:
    got = headphone_monitor_params({"monitorMode": "binaural", "monitorHrtf": " builtin ", "monitorRoom": 35, "monitorLfeCutDb": 10})
    assert got == {"mode": "binaural", "hrtf": "builtin", "room": 0.35, "lfe_db": -10.0}


def test_binaural_clamps_and_survives_bad_values() -> None:
    got = headphone_monitor_params({"monitorMode": "binaural", "monitorHrtf": "", "monitorRoom": 500, "monitorLfeCutDb": 99})
    assert got == {"mode": "binaural", "room": 1.0, "lfe_db": -30.0}
    assert headphone_monitor_params({"monitorMode": "binaural", "monitorRoom": None}) == {"mode": "binaural", "hrtf": "builtin"}
