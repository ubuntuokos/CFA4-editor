# SPDX-License-Identifier: GPL-3.0-or-later
"""The VFX Graph panel (CFA4-VFX-001, E3a): the list, the read-only canvas, automation ids, hostile answers."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels import vfx_graph as vg  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.pending: list[tuple[str, dict[str, Any], Any, Any]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.pending.append((command, params or {}, on_reply, on_error))
        return len(self.pending)

    def take(self, command: str, graph: int | None = None) -> tuple[Any, Any]:
        for i, (c, p, ok, err) in enumerate(self.pending):
            if c == command and p.get("graph") == graph:
                del self.pending[i]
                return ok, err
        raise AssertionError(f"no pending {command} {graph}")


BIG = 2**63 + 5
LIST = {"graphs": [{"id": 7, "name": "Key and glow", "clip": 3, "nodes": 3, "edges": 2}, {"id": BIG, "name": "B", "clip": None, "nodes": 0, "edges": 0}]}
GRAPH = {
    "id": 7, "name": "Key and glow", "clip": 3,
    "nodes": [
        {"id": 1, "kind": "input", "params": {}, "pos": [0, 0]},
        {"id": 2, "kind": "gaussian_blur", "params": {"blurriness": 12.5}, "pos": [220, 30]},
        {"id": 3, "kind": "output", "params": {}, "pos": [440, 0]},
    ],
    "edges": [{"from": 1, "fromPort": "out", "to": 2, "toPort": "in"}, {"from": 2, "fromPort": "out", "to": 3, "toPort": "in"}],
}
EFFECTS = [{"id": "gaussian_blur", "name": "Gaussian Blur", "category": ["Video Effects", "Blur & Sharpen"],
            "paramInfo": [{"id": "blurriness", "name": "Blurriness"}]}]


def opened(engine: FakeEngine) -> Any:
    panel = vg.VfxGraphPanel(engine)
    panel.resize(500, 600)
    panel.show()
    panel.watch(True)
    engine.take("effects.list")[0](EFFECTS, None)
    engine.take("vfx.graph.list")[0](LIST, None)
    return panel


def test_list_canvas_and_automation_ids(app: Any) -> None:
    engine = FakeEngine()
    panel = opened(engine)
    first = panel.graphs.topLevelItem(0)
    assert first is not None
    assert [first.text(i) for i in range(4)] == ["Key and glow", "3", "2", "3"]
    engine.take("vfx.graph.list", 7)[0](GRAPH, None)  # the first filling selects the first graph
    assert [n.title for n in panel.view.nodes.values()] == ["Input", "Gaussian Blur", "Output"]
    assert len(panel.view.edges) == 2
    assert panel.view.nodes[2].category == "Blur & Sharpen" and "Blurriness: 12.5" in panel.view.nodes[2].toolTip()
    assert (panel.view.nodes[2].pos().x(), panel.view.nodes[2].pos().y()) == (220, 30)
    assert (panel.view.nodes[1].inputs, panel.view.nodes[1].outputs) == ([], ["out"])
    app.processEvents()
    assert [i for i, _r, _l in panel.view.automation_parts()] == ["vfx.node.1", "vfx.node.2", "vfx.node.3"]
    assert [i for i, _r, _l in panel.graphs.automation_parts()] == ["vfx.graph.7", f"vfx.graph.{BIG}"]
    assert panel.status.text() == ""
    assert not panel.grab().isNull()  # every paint path runs


def test_a_refresh_keeps_the_view_and_a_deleted_graph_stays_deselected(app: Any) -> None:
    engine = FakeEngine()
    panel = opened(engine)
    engine.take("vfx.graph.list", 7)[0](GRAPH, None)
    panel.set_ui_state({"zoom": 2.0})
    panel.project_changed()
    engine.take("vfx.graph.list")[0](LIST, None)
    engine.take("vfx.graph.list", 7)[0](GRAPH, None)
    assert panel.view.zoom == pytest.approx(2.0)
    # a late graph answer after the graph was deleted brings nothing back
    panel.project_changed()
    engine.take("vfx.graph.list")[0](LIST, None)
    late = engine.take("vfx.graph.list", 7)[0]
    panel.project_changed()
    engine.take("vfx.graph.list")[0]({"graphs": LIST["graphs"][1:]}, None)
    late(GRAPH, None)
    assert panel.selected is None and not panel.view.nodes and not panel.graphs.selectedItems()
    assert panel.status.text() == "Select a graph to see it."
    assert not [c for c in engine.pending if c[0] == "vfx.graph.list"]
    # an older list answer than the newest one is ignored
    panel.refresh()
    old = engine.take("vfx.graph.list")[0]
    panel.refresh()
    engine.take("vfx.graph.list")[0]({"graphs": []}, None)
    old(LIST, None)
    assert panel.graphs.topLevelItemCount() == 0 and panel.status.text() == "No VFX graphs in this project."


def test_selection_and_state_for_the_control_channel(app: Any) -> None:
    engine = FakeEngine()
    panel = opened(engine)
    panel.set_ui_state({"graph": BIG})
    assert engine.pending[-1][:2] == ("vfx.graph.list", {"graph": BIG})
    assert panel.ui_state()["graph"] == BIG
    for bad in ({"graph": 99}, {"zoom": float("nan")}, {"zoom": True}, {"pan": 1}):
        with pytest.raises(ValueError):
            panel.set_ui_state(bad)


def test_hostile_answers(app: Any) -> None:
    engine = FakeEngine()
    panel = vg.VfxGraphPanel(engine)
    panel.refresh()
    engine.take("vfx.graph.list")[1]("<b>no</b>")
    assert panel.status.text() == "<b>no</b>"
    lists: list[Any] = [None, [], {"graphs": "x"}, {"graphs": [7, {"id": -1}, {"id": True}, {"id": 2**70}]}]
    for answer in lists:
        panel.set_graphs(answer)
        assert panel.graphs.topLevelItemCount() == 0
    panel.set_graphs({"graphs": [{"id": 1, "name": 4, "nodes": "many", "clip": []}]})
    panel.set_graph({"id": 1, "nodes": [
        7, {"id": "a"}, {"id": 1, "kind": "<img>", "pos": [float("nan"), 10**400], "params": {"<b>": 1e308, "x": "y"}},
        {"id": 1, "kind": "dup"}, {"id": 2, "pos": "here", "params": [1]},
    ], "edges": [None, {"from": 1, "to": 99}, {"from": 1, "fromPort": 5, "to": 2, "toPort": "p" * 10_000}]})
    assert sorted(panel.view.nodes) == [1, 2] and len(panel.view.edges) == 1
    assert (panel.view.nodes[1].pos().x(), panel.view.nodes[1].pos().y()) == (0, 0)
    assert "<img>" not in panel.view.nodes[1].toolTip()
    assert not panel.grab().isNull()
    many = [{"id": i, "kind": "k", "pos": [i, 0]} for i in range(vg.MAX_NODES + 10)]
    panel.set_graph({"id": 1, "nodes": many, "edges": [{"from": 0, "fromPort": str(i), "to": 1, "toPort": str(i)} for i in range(100)]})
    assert len(panel.view.nodes) == vg.MAX_NODES and len(panel.view.nodes[0].outputs) == vg.MAX_PORTS


def test_the_panel_is_in_the_window_menu_and_has_no_literal_colours(app: Any) -> None:
    from pathlib import Path

    from cfa4_qt.window_menu import PANELS
    from test_design_tokens import LITERAL_COLOUR

    assert "VFX Graph" in [p.title for p in PANELS]
    assert not LITERAL_COLOUR.search(Path(vg.__file__).read_text(encoding="utf-8"))
