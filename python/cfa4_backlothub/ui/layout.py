"""A layered layout of a workflow's states (pure, no Qt): the columns are the shortest distance from the initial state."""

from __future__ import annotations

from collections import deque
from collections.abc import Mapping, Sequence
from typing import Any


def layers(definition: Mapping[str, Any]) -> list[list[str]]:
    """The states grouped by their distance from ``initial`` (unreachable ones last), each group in definition order."""
    states: Sequence[str] = [str(s) for s in definition.get("states", [])]
    edges: dict[str, list[str]] = {s: [] for s in states}
    for tr in definition.get("transitions", []):
        for src in tr.get("from", []):
            if str(src) in edges and str(tr.get("to")) in edges:
                edges[str(src)].append(str(tr["to"]))
    initial = str(definition.get("initial", states[0] if states else ""))
    depth: dict[str, int] = {}
    if initial in edges:
        depth[initial] = 0
        queue = deque([initial])
        while queue:
            cur = queue.popleft()
            for nxt in edges[cur]:
                if nxt not in depth:
                    depth[nxt] = depth[cur] + 1
                    queue.append(nxt)
    last = max(depth.values(), default=-1) + 1
    for s in states:
        depth.setdefault(s, last)
    count = max(depth.values(), default=-1) + 1
    return [[s for s in states if depth[s] == d] for d in range(count) if any(depth[s] == d for s in states)]
