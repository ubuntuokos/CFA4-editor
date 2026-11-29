"""GPU Unlock card table (CFA4-SETTINGS-HW-007, ``docs/plans/CFA4-SETTINGS-HW-007.md``).

The Settings ▸ Hardware & Devices pages show, for every NVIDIA GPU, whether the GPU Unlock kernel
module (FP16/BF16/TF32 tensor rate on GeForce cards) supports that exact PCI device id, from a pinned
upstream snapshot. CFA4 never downloads the list at run time and never ships upstream code: the
upstream module is GPL-2.0-only (AGENTS.md, CFA4 section; ADR-0017 item 7).

Two steps, both run by a developer:

``fetch``
    Clones the pinned upstream commits (network) and writes the *facts* they state to
    ``crates/route/data/gpu_unlock_snapshot.json``: PCI ids, opt-in flags, the README's "stable"
    model list, the pci.ids names. Facts only, no upstream code.
``render``
    Classifies every id by the plan's rules (§3) and writes the Rust table
    ``crates/route/src/gpu_unlock_table.rs``. No network. ``--check`` fails when the committed
    table differs from what the JSON gives (the test suite runs this).

Usage::

    python -m cfa4_devtools.gpu_unlock_snapshot fetch [--workdir DIR]
    python -m cfa4_devtools.gpu_unlock_snapshot render [--check]
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
SNAPSHOT_JSON = ROOT / "crates" / "route" / "data" / "gpu_unlock_snapshot.json"
TABLE_RS = ROOT / "crates" / "route" / "src" / "gpu_unlock_table.rs"

# Pinned upstreams (plan §2). Change a commit here, run ``fetch`` and ``render``, and send the
# result as its own PR with the new commits (plan D5).
SOURCES: list[dict[str, str]] = [
    {
        "key": "zagitta",
        "project": "Zagitta/gpu-unlock",
        "url": "https://github.com/Zagitta/gpu-unlock",
        "commit": "7eb51bccae0a0b7e599e084d971170e9a1e82d0c",
        "date": "2026-10-28",
        "version": "2.0.0",
        "licence": "GPL-2.0-only",
    },
    {
        "key": "ada-fork",
        "project": "JustAResearcher/gpu-unlock-ada",
        "url": "https://github.com/JustAResearcher/gpu-unlock-ada",
        "commit": "d28c485418c3d9d034cd4bac19200bc33dd3453b",
        "date": "2026-10-25",
        "version": "1.1.1",
        "licence": "GPL-2.0-only",
    },
]
WATCH_SOURCES: list[dict[str, str]] = [
    {
        "project": "bird/vgpu-unlock-blackwell",
        "url": "https://github.com/bird/vgpu-unlock-blackwell",
        "commit": "22d2b112e20981565d543b74745c8c02bf4e8960",
        "date": "2026-03-31",
        "licence": "MIT",
        "device": "2b85",
        "status": "hardware_blocked",
        "note": "vGPU on the RTX 5090: the GSP firmware stops at fused-off VF PRIV registers.",
        "marker": "Hardware-blocked",
    },
    {
        "project": "olealgoritme/blackwell-vgpu-unlock",
        "url": "https://github.com/olealgoritme/blackwell-vgpu-unlock",
        "commit": "984ade9f53623721c5850f0ce96331351e1040d3",
        "date": "2026-07-18",
        "licence": "MIT",
        "device": "2b85",
        "status": "partly_working",
        "note": "RTX 5090 shown as RTX PRO 6000: CUDA in one Linux guest; no graphics, one vGPU, no Windows guest. Needs NVIDIA's vGPU driver and licence.",
        "marker": "CUDA / compute inside the Linux guest",
    },
]
PCI_IDS = {
    "project": "pciutils/pciids",
    "url": "https://github.com/pciutils/pciids",
    "commit": "7b6197832f81cf2a4ce0709b6dca304e1473b83c",
}
# Ids the plan names besides the upstream lists: the reference machine's cards and the RTX 5090.
EXTRA_NAMED_IDS = ("24b0", "25b0", "2b85")
# Upstream measurement tied to the exact PCI id, admitted without an experimental switch (plan §3,
# D1). ``fetch`` checks that the Ada fork's README still names the id with a before/after table.
MEASURED = {"2684": "ada-fork"}
# Ids in the stable model list whose board never reached retail (plan §4).
NOT_RETAIL = {"2205"}

CARD_RE = re.compile(r"\b(TU10[246]|GA10[0-7]|AD10[2-7])\((0x[0-9a-f]{4})\)")
GU_DEFINE_RE = re.compile(r"#define\s+(GU_AD10\w+)\s+0x([0-9a-f]{4})u")
EXPERIMENTAL_RE = re.compile(r"\{\s*(GU_\w+),\s*&(\w+),\s*(true|false),")
MODEL_RE = re.compile(r"RTX (\d{4}(?: Ti)?)")


def _git_checkout(url: str, commit: str, dest: Path) -> Path:
    subprocess.run(["git", "init", "-q", str(dest)], check=True)
    subprocess.run(["git", "-C", str(dest), "fetch", "-q", "--depth", "1", url, commit], check=True)
    subprocess.run(["git", "-C", str(dest), "checkout", "-q", "FETCH_HEAD"], check=True)
    return dest


def _array_body(text: str, name: str) -> str:
    start = text.index(name)
    return text[text.index("{", start) : text.index("};", start)]


def parse_zagitta(recipes_c: str, readme: str) -> dict[str, Any]:
    cards = [{"device": dev[2:], "chip": chip} for chip, dev in CARD_RE.findall(_array_body(recipes_c, "cards[]"))]
    row = next(line for line in readme.splitlines() if line.startswith("| **Ampere**"))
    text = row.split("|")[2].strip()
    models: list[str] = []
    for part in (p.strip() for p in text.split(",")):
        if part.startswith("plus RTX "):
            for m in part.removeprefix("plus RTX ").removesuffix(" GPUs").removesuffix(" Laptop").split("/"):
                models.append(f"{m} Laptop")
        else:
            models.append(part.removeprefix("RTX "))
    return {"cards": cards, "stable_ampere_models": models}


def parse_ada_fork(main_c: str, headers: str, readme: str) -> dict[str, Any]:
    defines = dict(GU_DEFINE_RE.findall(headers))
    supported = re.findall(r"0x([0-9a-f]{4})", re.sub(r"/\*.*?\*/", "", _array_body(main_c, "supported_ids[]"), flags=re.S))
    experimental = [
        {"device": defines[name], "flag": flag, "exact": exact == "true"}
        for name, flag, exact in EXPERIMENTAL_RE.findall(_array_body(main_c, "experimental_ids[]"))
    ]
    for dev in MEASURED:
        if f"`10de:{dev}`" not in readme or "| Mode | Before | After |" not in readme:
            raise SystemExit(f"ada fork README no longer shows the measurement for 10de:{dev}")
    return {"supported": supported, "experimental": experimental}


def parse_pci_names(pci_ids: str, wanted: set[str]) -> dict[str, str]:
    names: dict[str, str] = {}
    in_nvidia = False
    for line in pci_ids.splitlines():
        if line.startswith("10de "):
            in_nvidia = True
        elif line and not line.startswith(("\t", "#")):
            in_nvidia = False
        elif in_nvidia and re.match(r"^\t[0-9a-f]{4} ", line):
            dev, name = line[1:5], line[5:].strip()
            if dev in wanted:
                names[dev] = name
    return names


def fetch(workdir: Path) -> dict[str, Any]:
    z = _git_checkout(SOURCES[0]["url"], SOURCES[0]["commit"], workdir / "zagitta")
    a = _git_checkout(SOURCES[1]["url"], SOURCES[1]["commit"], workdir / "ada-fork")
    zagitta = parse_zagitta((z / "kernel/gpu_unlock/recipes.c").read_text(), (z / "README.md").read_text())
    headers = "\n".join(p.read_text() for p in sorted((a / "kernel/gpu_unlock").glob("*.h")))
    ada = parse_ada_fork((a / "kernel/gpu_unlock/main.c").read_text(), headers, (a / "README.md").read_text())
    watchlist = []
    for w in WATCH_SOURCES:
        d = _git_checkout(w["url"], w["commit"], workdir / w["project"].replace("/", "_"))
        if w["marker"] not in (d / "README.md").read_text():
            raise SystemExit(f"{w['project']}: README no longer says {w['marker']!r}; review the watch-list row")
        watchlist.append({k: v for k, v in w.items() if k != "marker"})
    p = _git_checkout(PCI_IDS["url"], PCI_IDS["commit"], workdir / "pciids")
    wanted = {c["device"] for c in zagitta["cards"]} | set(ada["supported"]) | {e["device"] for e in ada["experimental"]}
    names = parse_pci_names((p / "pci.ids").read_text(encoding="utf-8", errors="replace"), wanted | set(EXTRA_NAMED_IDS))
    return {
        "snapshot_date": "2026-11-29",
        "sources": SOURCES,
        "pci_ids": PCI_IDS,
        "zagitta": zagitta,
        "ada_fork": ada,
        "pci_names": dict(sorted(names.items())),
        "watchlist": watchlist,
    }


@dataclass(frozen=True)
class Row:
    device: str
    name: str
    chip: str
    status: str
    source: str
    opt_in: str | None
    exact_address: bool
    laptop: bool


def _bracket_name(full: str) -> str:
    m = re.search(r"\[(.*)\]", full)
    return m.group(1) if m else ""


def _laptop(full: str) -> bool:
    return bool(re.search(r"Mobile|Laptop|Max-Q", full)) or bool(re.match(r"^\w+M\b", full))


def classify(facts: dict[str, Any]) -> list[Row]:
    names: dict[str, str] = facts["pci_names"]
    stable = set(facts["zagitta"]["stable_ampere_models"])
    ada = facts["ada_fork"]
    experimental = {e["device"]: e for e in ada["experimental"]}
    zagitta_chip = {c["device"]: c["chip"] for c in facts["zagitta"]["cards"]}
    rows: list[Row] = []
    ada_ids = set(ada["supported"]) | set(experimental)
    for dev in sorted(set(zagitta_chip) | ada_ids):
        full = names.get(dev, "")
        name = _bracket_name(full)
        chip = zagitta_chip.get(dev) or full.split(" ")[0].rstrip("M") or "?"
        laptop = _laptop(full)
        if dev in experimental:
            e = experimental[dev]
            rows.append(Row(dev, name, chip, "experimental", "ada-fork", e["flag"], bool(e["exact"]), laptop))
        elif dev in MEASURED:
            rows.append(Row(dev, name, chip, "measured", MEASURED[dev], None, False, laptop))
        elif chip.startswith("AD"):
            raise SystemExit(f"10de:{dev}: an Ada id neither measured nor experimental; extend the rules")
        elif dev not in zagitta_chip:
            # in the Ada fork's base list only (GA107 RTX 3050 6GB): one card report
            rows.append(Row(dev, name, chip, "reported", "ada-fork", None, False, laptop))
        elif chip.startswith("TU"):
            rows.append(Row(dev, name, chip, "untested", "zagitta", None, False, laptop))
        else:
            m = MODEL_RE.search(name)
            model = (m.group(1) + (" Laptop" if laptop else "")) if m else ""
            ok = bool(m) and "Engineering Sample" not in name and "CMP" not in name and dev not in NOT_RETAIL
            rows.append(Row(dev, name, chip, "reported" if ok and model in stable else "untested", "zagitta", None, False, laptop))
    return rows


def _rs(s: str) -> str:
    return json.dumps(s, ensure_ascii=False)


def render(facts: dict[str, Any]) -> str:
    rows = classify(facts)
    out = [
        "// @generated by python/cfa4_devtools/gpu_unlock_snapshot.py from",
        "// crates/route/data/gpu_unlock_snapshot.json (CFA4-SETTINGS-HW-007). Do not edit by hand:",
        "// change the pinned commits in the script, run `fetch` and `render`.",
        "",
        "use super::{Card, Source, Status, WatchItem, WatchStatus};",
        "",
        f"pub(super) const SNAPSHOT_DATE: &str = {_rs(facts['snapshot_date'])};",
        "",
        "pub(super) const SOURCES: &[Source] = &[",
    ]
    for s in facts["sources"]:
        out.append(
            f"    Source {{ key: {_rs(s['key'])}, project: {_rs(s['project'])}, url: {_rs(s['url'])}, "
            f"commit: {_rs(s['commit'])}, date: {_rs(s['date'])}, version: {_rs(s['version'])}, licence: {_rs(s['licence'])} }},"
        )
    out += ["];", "", "pub(super) const CARDS: &[Card] = &["]
    status = {"measured": "Measured", "reported": "Reported", "experimental": "Experimental", "untested": "Untested"}
    for r in rows:
        opt = f"Some({_rs(r.opt_in)})" if r.opt_in else "None"
        out.append(
            f"    Card {{ device: 0x{r.device}, name: {_rs(r.name)}, chip: {_rs(r.chip)}, status: Status::{status[r.status]}, "
            f"source: {_rs(r.source)}, opt_in: {opt}, exact_address: {str(r.exact_address).lower()}, laptop: {str(r.laptop).lower()} }},"
        )
    out += ["];", "", "pub(super) const WATCHLIST: &[WatchItem] = &["]
    ws = {"hardware_blocked": "HardwareBlocked", "partly_working": "PartlyWorking"}
    for w in facts["watchlist"]:
        out.append(
            f"    WatchItem {{ project: {_rs(w['project'])}, url: {_rs(w['url'])}, commit: {_rs(w['commit'])}, date: {_rs(w['date'])}, "
            f"device: 0x{w['device']}, status: WatchStatus::{ws[w['status']]}, licence: {_rs(w['licence'])}, note: {_rs(w['note'])} }},"
        )
    out += ["];", ""]
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0] if __doc__ else None)
    sub = ap.add_subparsers(dest="cmd", required=True)
    f = sub.add_parser("fetch", help="clone the pinned upstreams and rewrite the facts JSON")
    f.add_argument("--workdir", type=Path)
    r = sub.add_parser("render", help="write the Rust table from the facts JSON")
    r.add_argument("--check", action="store_true", help="fail when the committed table is out of date")
    args = ap.parse_args(argv)
    if args.cmd == "fetch":
        if args.workdir:
            facts = fetch(args.workdir)
        else:
            with tempfile.TemporaryDirectory() as tmp:
                facts = fetch(Path(tmp))
        SNAPSHOT_JSON.parent.mkdir(parents=True, exist_ok=True)
        SNAPSHOT_JSON.write_text(json.dumps(facts, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"wrote {SNAPSHOT_JSON.relative_to(ROOT)}")
        return 0
    text = render(json.loads(SNAPSHOT_JSON.read_text(encoding="utf-8")))
    if args.check:
        if not TABLE_RS.exists() or TABLE_RS.read_text(encoding="utf-8") != text:
            print(f"{TABLE_RS.relative_to(ROOT)} is out of date: run `python -m cfa4_devtools.gpu_unlock_snapshot render`", file=sys.stderr)
            return 1
        return 0
    TABLE_RS.write_text(text, encoding="utf-8")
    print(f"wrote {TABLE_RS.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
