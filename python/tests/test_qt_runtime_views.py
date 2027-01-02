"""The six views of the Inference Runtime page (MR-13; NAI N8: ``Unverified`` is never green)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication, QComboBox, QLabel, QPushButton, QTreeWidget, QTreeWidgetItem, QWidget  # noqa: E402

from cfa4_qt.ai_runtime_errors import OLD_SERVICE  # noqa: E402
from cfa4_qt.panels.settings_runtime_views import COLORS, VALIDATED, RuntimeViews, state_of  # noqa: E402

GREEN = COLORS[VALIDATED]
DEVICES = {"devices": [
    {"id": "gpu:0", "vendor": "Nvidia", "model": "RTX A4000", "memory": {"dedicated_vram_total_bytes": 16 << 30},
     "topology": {"display_attached": True}, "utilization_percent": 7, "temperature_celsius": 41},
    {"id": "gpu:1", "vendor": "Amd", "model": "X", "memory": {}},
]}
MODELS = [{"manifest": {"id": "relu", "display_name": "Relu"}, "state": "Resident", "resident_devices": ["gpu:0"]}]
OVERVIEW: dict[str, Any] = {
    "providers": [{"providerId": "ort", "displayName": "ONNX Runtime", "kind": "onnx_runtime", "version": "1.2", "status": "available"}],
    "technologies": [{"id": "llama", "version": "b1", "name": "llama.cpp CUDA", "backend": "Cuda", "matrix": [
        {"deviceId": "gpu:0", "status": "build_validated", "approvedForAutoSelection": False, "reason": "build only"},
    ]}],
    "cache": {"totalBytes": 3 << 20, "entries": [{"key": "abc", "modelId": "relu", "deviceArch": "sm86", "precision": "fp16", "profile": "fast", "sizeBytes": 3 << 20, "compileMs": 9, "state": "ready"}]},
    "decisions": [{"timestampMs": 1_800_000_000_000, "rationale": "cuda rejected", "outcomes": [
        {"attempt": 1, "status": "failed", "errorCode": "OOM", "device": "gpu:0", "fallback": "cuda -> cpu: out of memory", "runMs": 5, "loadMs": 2},
    ]}],
}


class FakeEngine:
    def __init__(self, error: str | None = None) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []
        self.error = error

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.sent.append((command, params))
        if self.error:
            on_error(self.error)
            return
        replies = {"aiRuntime.devices": DEVICES, "aiRuntime.models": MODELS, "aiRuntime.overview": OVERVIEW}
        on_reply(replies.get(command, {"removed": 1}))


@pytest.fixture(scope="module")
def app() -> Any:
    return QApplication.instance() or QApplication([])


def views(engine: FakeEngine) -> tuple[QWidget, RuntimeViews]:
    parent = QWidget()
    made = RuntimeViews(engine, parent)
    made.refresh()
    return parent, made


def item(made: RuntimeViews, name: str, row: int) -> QTreeWidgetItem:
    found = made.trees[name].topLevelItem(row)
    assert found is not None
    return found


def lines(made: RuntimeViews, name: str) -> list[list[str]]:
    tree = made.box.findChild(QTreeWidget, f"settings.runtime.views.{name}")
    assert tree is not None
    return [[item(made, name, i).text(c) for c in range(tree.columnCount())] for i in range(tree.topLevelItemCount())]


def colour(made: RuntimeViews, name: str, row: int, column: int) -> str:
    return item(made, name, row).foreground(column).color().name()


def test_an_unverified_nvidia_card_shows_status_reason_and_fallback_and_is_not_green(app: Any) -> None:
    _parent, made = views(FakeEngine())
    nvidia = lines(made, "devices")[0]
    assert "RTX A4000" in nvidia[0] and "Display GPU" in nvidia[0]
    assert nvidia[1] == "16,384 MiB" and nvidia[2] == "7 %" and nvidia[3] == "41 °C"
    assert nvidia[4:] == ["Unverified", "build only", "cuda -> cpu: out of memory"]
    assert colour(made, "devices", 0, 4) != GREEN
    assert lines(made, "devices")[1][4:6] == ["Unverified", "No validation evidence for this device."]


def test_only_an_approved_cell_is_green() -> None:
    assert state_of({"status": "approved_for_auto_selection", "approvedForAutoSelection": True}) == VALIDATED
    for status in ("discovered", "build_validated", "device_validated", "stability_validated", "blocked", None, "x"):
        assert state_of({"status": status, "approvedForAutoSelection": True}) != VALIDATED
    assert state_of({"status": "approved_for_auto_selection"}) != VALIDATED


def test_the_other_views_show_what_the_engine_said(app: Any) -> None:
    _parent, made = views(FakeEngine())
    runtimes = [row[0] for row in lines(made, "runtimes")]
    assert "ONNX Runtime" in runtimes and "llama.cpp CUDA · gpu:0" in runtimes and "ROCm" in runtimes
    assert lines(made, "models") == [["Relu", "Resident", "gpu:0", "fast", "fp16"]]
    assert lines(made, "cache") == [["relu", "sm86", "fp16", "3 MiB", "9 ms", "ready"]]
    assert lines(made, "statistics")[0][1:4] == ["gpu:0", "2 ms", "5 ms"]
    assert lines(made, "diagnostics")[0][1:4] == ["Failed", "OOM", "cuda -> cpu: out of memory"]
    size = made.box.findChild(QLabel, "settings.runtime.views.cacheSize")
    assert size is not None and size.text() == "Size: 3 MiB"


def test_the_vendor_filter_hides_the_other_vendors(app: Any) -> None:
    _parent, made = views(FakeEngine())
    combo = made.box.findChild(QComboBox, "settings.runtime.views.vendor")
    assert combo is not None
    combo.setCurrentIndex(combo.findData("Amd"))
    assert [row[0].split()[0] for row in lines(made, "devices")] == ["gpu:1"]
    names = [row[0] for row in lines(made, "runtimes")]
    assert "CUDA" not in names and "ROCm" in names and not any("llama" in n for n in names)


def test_the_cache_actions_send_the_selected_key_and_the_limit_in_bytes(app: Any) -> None:
    engine = FakeEngine()
    _parent, made = views(engine)
    delete = made.box.findChild(QPushButton, "settings.runtime.views.cacheDelete")
    apply = made.box.findChild(QPushButton, "settings.runtime.views.cacheApply")
    assert delete is not None and apply is not None
    delete.click()  # nothing selected: nothing sent
    assert not any(c == "aiRuntime.cacheDelete" for c, _ in engine.sent)
    made.trees["cache"].setCurrentItem(item(made, "cache", 0))
    delete.click()
    assert ("aiRuntime.cacheDelete", {"key": "abc"}) in engine.sent
    made.limit.setValue(10)
    apply.click()
    assert ("aiRuntime.cacheLimit", {"limitBytes": 10 << 20}) in engine.sent


def test_an_old_service_and_a_hostile_reply_do_not_break_the_views(app: Any) -> None:
    _parent, made = views(FakeEngine("AI_RUNTIME_NOT_FOUND: no such route"))
    error = made.box.findChild(QLabel, "settings.runtime.views.error")
    assert error is not None and error.text() == OLD_SERVICE
    made.data = {"devices": [{"id": 1, "memory": 3, "topology": []}], "models": [{"manifest": 1, "state": {"Incompatible": {}}, "resident_devices": 4}],
                 "overview": {"providers": 5, "technologies": [{"matrix": "x"}], "cache": {"entries": [None, {}], "totalBytes": "?"}, "decisions": [{"timestampMs": 10**30, "outcomes": [{"fallback": "x" * 10_000}]}]}}
    made.paint()
    assert lines(made, "models")[0][1] == "Incompatible"
