"""CFA4-SETTINGS-HW-007: the GPU Unlock table is generated from the committed facts, by the plan's rules."""

from __future__ import annotations

import json
from collections import Counter

from cfa4_devtools import gpu_unlock_snapshot as snap


def _facts() -> dict[str, object]:
    return json.loads(snap.SNAPSHOT_JSON.read_text(encoding="utf-8"))  # type: ignore[no-any-return]


def test_committed_table_matches_the_facts() -> None:
    assert snap.main(["render", "--check"]) == 0


def test_counts_follow_the_plan() -> None:
    rows = snap.classify(_facts())
    assert len(rows) == 88
    assert Counter(r.status for r in rows) == {"measured": 1, "reported": 32, "experimental": 16, "untested": 39}
    by_id = {r.device: r for r in rows}
    assert "25b0" not in by_id and "24b0" not in by_id  # the reference machine's RTX A1000 / A4000
    assert by_id["2705"].opt_in == "ad103_experimental" and by_id["2705"].exact_address
    assert by_id["2685"].opt_in == "rtx4090d_experimental" and not by_id["2685"].exact_address
    assert by_id["2205"].status == "untested"  # never sold
    assert by_id["24a0"].status == "untested" and by_id["24a0"].laptop  # 3070 Ti Laptop is not on the stable list
    assert by_id["249d"].status == "reported" and by_id["249d"].laptop


def test_parsers_read_small_inputs() -> None:
    recipes = "static const struct gu_card cards[] = {\n\tGA104(0x2484), TU102(0x1e04),\n};\n"
    readme = "| **Ampere** (RTX 30) | RTX 3060, 3070 Ti, plus RTX 3070/3080 Laptop GPUs | Stable |\n"
    z = snap.parse_zagitta(recipes, readme)
    assert z["cards"] == [{"device": "2484", "chip": "GA104"}, {"device": "1e04", "chip": "TU102"}]
    assert z["stable_ampere_models"] == ["3060", "3070 Ti", "3070 Laptop", "3080 Laptop"]
    main_c = (
        "static const unsigned short supported_ids[] = {\n\t/* AD102 */ 0x2684,\n\t0x2584,\n};\n"
        "} experimental_ids[] = {\n\t{ GU_AD103_RTX_4070, &ad103_experimental, true, \"AD103\" },\n};\n"
    )
    ada = snap.parse_ada_fork(main_c, "#define GU_AD103_RTX_4070 0x2709u\n", "`10de:2684`\n| Mode | Before | After |\n")
    assert ada == {"supported": ["2684", "2584"], "experimental": [{"device": "2709", "flag": "ad103_experimental", "exact": True}]}
    pci = "10de  NVIDIA Corporation\n\t2484  GA104 [GeForce RTX 3070]\n\t\t1043 0001  sub\n1002  AMD\n\t2484  other\n"
    assert snap.parse_pci_names(pci, {"2484"}) == {"2484": "GA104 [GeForce RTX 3070]"}
