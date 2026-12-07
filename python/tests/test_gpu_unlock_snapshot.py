"""GPU Unlock snapshot script (CFA4-SETTINGS-HW-007 L1): the readers on small upstream-shaped texts,
the status rules, and the committed Rust table being exactly what the script renders (byte for byte)."""

from __future__ import annotations

from cfa4_devtools import gpu_unlock_snapshot as g

RECIPES = """
static const struct gu_card cards[] = {
	TU104(0x1e81),
	AD102(0x2684), AD102(0x2685),
	GA102(0x2200), GA102(0x2204), GA102(0x2205), GA102(0x222b),
	GA104(0x249d), GA104(0x24e0),
	GA106(0x2504),
};
"""
README = """
| Generation | Cards | Status |
|---|---|---|
| **Ampere** (RTX 30) | RTX 3060, 3070, 3080 Ti, 3090, plus RTX 3070/3080 Laptop GPUs | Stable, 100+ user reports |
| **Turing** (RTX 20) | RTX 2080 SUPER | Experimental |
"""
ADA_MAIN = """
static const unsigned short supported_ids[] = {
	/* AD102: GeForce RTX 4090 */
	0x2684,
	/* GA106 (validated only on RTX 3060 12GB 0x2504) */
	0x2504,
	/* GA107 (validated only on RTX 3050 6GB 0x2584); same HAL */
	0x2584,
};
} experimental_ids[] = {
	{ GU_AD102_RTX_4090_D, &rtx4090d_experimental, false, "RTX 4090 D" },
};
"""
ADA_H = "#define GU_AD102_RTX_4090_D 0x2685u\n"
PCI = """10de  NVIDIA Corporation
	1e81  TU104 [GeForce RTX 2080 SUPER]
	2200  GA102
	2204  GA102 [GeForce RTX 3090]
	2205  GA102 [GeForce RTX 3080 Ti 20GB]
	222b  GA102 [GeForce RTX 3090 Engineering Sample]
	249d  GA104M [GeForce RTX 3070 Mobile / Max-Q]
	24e0  GA104M [Geforce RTX 3070 Ti Laptop GPU]
	2504  GA106 [GeForce RTX 3060 Lite Hash Rate]
	2584  GA107 [GeForce RTX 3050 6GB]
	2684  AD102 [GeForce RTX 4090]
	2685  AD102 [GeForce RTX 4090 D]
		1043 8888  a subsystem line
10df  Emulex Corporation
	2204  not NVIDIA
"""


def test_readers() -> None:
    assert g.zagitta_ids(RECIPES)[:3] == [(0x1E81, "TU104"), (0x2684, "AD102"), (0x2685, "AD102")]
    assert g.stable_models(README) == ({"3060", "3070", "3080 Ti", "3090"}, {"3070", "3080"})
    supported, experimental, validated = g.ada_ids(ADA_MAIN, ADA_H)
    assert supported == {0x2684, 0x2504, 0x2584} and experimental == {0x2685: "rtx4090d_experimental"} and validated == {0x2504, 0x2584}
    names = g.pci_names(PCI)
    assert names[0x24E0] == ("GA104M", "GeForce RTX 3070 Ti Laptop GPU") and names[0x2200] == ("GA102", "") and names[0x2204][1] == "GeForce RTX 3090"


def test_rules() -> None:
    rows = {r.device: r for r in g.build(RECIPES, README, ADA_MAIN, ADA_H, PCI)}
    assert (rows[0x2684].status, rows[0x2684].source) == ("measured", "ada")
    assert (rows[0x2685].status, rows[0x2685].switch) == ("experimental", "rtx4090d_experimental")
    assert (rows[0x2204].status, rows[0x2204].source) == ("reported", "zagitta")
    assert (rows[0x2584].status, rows[0x2584].source) == ("reported", "ada")  # validated on one card
    assert (rows[0x2504].status, rows[0x2504].source) == ("reported", "zagitta")  # Ampere ids Zagitta lists come from Zagitta (D2)
    assert (rows[0x249d].status, rows[0x249d].laptop) == ("reported", True)  # 3070 laptop is on the list
    untested = {d for d, r in rows.items() if r.status == "untested"}
    assert untested == {0x1E81, 0x2200, 0x2205, 0x222B, 0x24E0}  # Turing, unnamed, never sold, sample, 3070 Ti laptop


def test_committed_table_is_what_the_script_renders() -> None:
    text = g.TABLE.read_text(encoding="utf-8")
    rows = g.parse(text)
    assert len(rows) == 88
    assert g.render(rows) == text
    counts = {s: sum(r.status == s for r in rows) for s in g.STATUSES}
    assert counts == {"measured": 1, "reported": 32, "experimental": 16, "untested": 39}
    assert {0x25B0, 0x24B0, 0x2B85}.isdisjoint(r.device for r in rows)  # the reference machine and Blackwell are not listed
