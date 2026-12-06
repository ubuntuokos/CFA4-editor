"""Regenerate the GPU Unlock card table (``crates/route/src/gpu_unlock_table.rs``) from pinned upstream
commits (CFA4-SETTINGS-HW-007 L1, ``docs/plans/CFA4-SETTINGS-HW-007.md`` §2–4).

The table holds facts only (PCI device id, card name, chip, status, source, opt-in switch, laptop flag);
no upstream code is copied. CFA4 downloads nothing at run time: this script runs by hand when an upstream
releases a new version (D5), and every refresh is its own PR with the new commits.

Usage::

    .venv/bin/python -m cfa4_devtools.gpu_unlock_snapshot            # clone the pinned commits, write the table
    .venv/bin/python -m cfa4_devtools.gpu_unlock_snapshot --sources DIR   # DIR/gpu-unlock, DIR/gpu-unlock-ada, DIR/pci.ids
    .venv/bin/python -m cfa4_devtools.gpu_unlock_snapshot --check    # exit 1 when the committed table differs

Rules (plan §3; the PCI device id decides, anything not listed is "unsupported" in the engine):

* **measured**: the upstream publishes paired stock/unlocked measurements for that exact id and admits it
  without an opt-in (``MEASURED``, the Ada fork's RTX 4090 report).
* **reported**: an Ampere id whose pci.ids model is on Zagitta's README "Stable" row (model names, not ids,
  so user reports, not a measurement), or an id the Ada fork says it validated on one card.
* **experimental**: an id the Ada fork admits only with its own opt-in switch (``experimental_ids``).
* **untested**: every other id the module accepts (Turing, engineering samples, reserved ids, CMP cards,
  unnamed ids, a card that was never sold).

Ada cards come from the Ada fork, Ampere and Turing cards from Zagitta (D2).
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TABLE = ROOT / "crates" / "route" / "src" / "gpu_unlock_table.rs"

# the pinned snapshot (plan §2); a refresh changes these and nothing else by hand
PINS: dict[str, tuple[str, str]] = {
    "gpu-unlock": ("https://github.com/Zagitta/gpu-unlock.git", "7eb51bccae0a0b7e599e084d971170e9a1e82d0c"),
    "gpu-unlock-ada": ("https://github.com/JustAResearcher/gpu-unlock-ada.git", "d28c485418c3d9d034cd4bac19200bc33dd3453b"),
    "pciids": ("https://github.com/pciutils/pciids.git", "7b6197832f81cf2a4ce0709b6dca304e1473b83c"),
}
# paired stock/unlocked measurements per exact id (the Ada fork's rtx4090-register-report.md)
MEASURED: frozenset[int] = frozenset({0x2684})
# accepted by the module, on the "Stable" model list by name, but never sold: no report can exist
NOT_SOLD: frozenset[int] = frozenset({0x2205})

STATUSES = ("measured", "reported", "experimental", "untested")
SOURCES = {"zagitta": "Zagitta", "ada": "AdaFork"}


@dataclass(frozen=True, order=True)
class Row:
    device: int
    name: str
    chip: str
    status: str
    source: str  # "zagitta" | "ada"
    switch: str = ""
    laptop: bool = False


# ----- upstream readers (plain text, never executed) -----
def zagitta_ids(recipes_c: str) -> list[tuple[int, str]]:
    """``(device, chip)`` of Zagitta's ``cards[]``: ``GA102(0x2204)``."""
    return [(int(dev, 16), chip) for chip, dev in re.findall(r"\b((?:TU|GA|AD|GB)\d{3})\(0x([0-9a-fA-F]{4})\)", recipes_c)]


def stable_models(readme: str) -> tuple[set[str], set[str]]:
    """The desktop and laptop models on the README's "Stable" row (``3060 Ti``, laptop ``3070``)."""
    row = next((line for line in readme.splitlines() if line.startswith("|") and "Stable" in line), "")
    cells = [c.strip() for c in row.strip("|").split("|")]
    text = cells[1] if len(cells) > 1 else ""
    desktop: set[str] = set()
    laptop: set[str] = set()
    main, _, extra = text.partition("plus")
    for part in main.replace("RTX", "").split(","):
        if part.strip():
            desktop.add(part.strip())
    m = re.search(r"RTX ([\d/ ]+) Laptop", extra)
    if m:
        laptop = {x.strip() for x in m.group(1).split("/") if x.strip()}
    return desktop, laptop


def ada_ids(main_c: str, headers: str) -> tuple[set[int], dict[int, str], set[int]]:
    """The Ada fork's admitted ids without an opt-in, its ``experimental_ids`` with their switch, and
    the ids it says it validated on one card (``validated only on … 0x2584``)."""
    consts = {name: int(v, 16) for name, v in re.findall(r"#define\s+(GU_\w+)\s+0x([0-9a-fA-F]+)u?", headers)}
    block = re.search(r"supported_ids\[\]\s*=\s*\{(.*?)\};", main_c, re.S)
    supported = {int(x, 16) for x in re.findall(r"0x([0-9a-fA-F]{4})", re.sub(r"/\*.*?\*/", "", block.group(1), flags=re.S))} if block else set()
    validated = {int(x, 16) for x in re.findall(r"validated only on [^)]*?0x([0-9a-fA-F]{4})", block.group(1))} if block else set()
    experimental: dict[int, str] = {}
    exp = re.search(r"experimental_ids\[\]\s*=\s*\{(.*?)\};", main_c, re.S)
    for const, switch in re.findall(r"\{\s*(GU_\w+)\s*,\s*&(\w+)\s*,", exp.group(1) if exp else ""):
        if const in consts:
            experimental[consts[const]] = switch
    return supported, experimental, validated


def pci_names(pci_ids: str) -> dict[int, tuple[str, str]]:
    """NVIDIA's ``device -> (chip, name)`` from pci.ids (``AD102 [GeForce RTX 4090]``)."""
    out: dict[int, tuple[str, str]] = {}
    inside = False
    for line in pci_ids.splitlines():
        if line.startswith("10de "):
            inside = True
            continue
        if inside and line and not line.startswith(("\t", "#")):
            break
        if inside and line.startswith("\t") and not line.startswith("\t\t"):
            dev, _, text = line.strip().partition("  ")
            m = re.match(r"([^\[]*?)\s*(?:\[(.*)\])?$", text)
            chip = (m.group(1) if m else text).split("/")[0].strip().split(" ")[0]
            name = (m.group(2) or "") if m else ""
            name = re.sub(r"^Geforce\b", "GeForce", name)
            try:
                out[int(dev, 16)] = (chip, name)
            except ValueError:
                continue
    return out


def _is_laptop(chip: str, name: str) -> bool:
    return chip.endswith("M") or bool(re.search(r"\b(Mobile|Max-Q|Laptop)\b", name))


def _model(name: str) -> str:
    """``GeForce RTX 3080 Ti 12GB`` -> ``3080 Ti``."""
    m = re.match(r"GeForce RTX (\d{4})( Ti)?\b", name)
    return (m.group(1) + (m.group(2) or "")) if m else ""


def build(recipes_c: str, readme: str, ada_main: str, ada_headers: str, pci_ids: str) -> list[Row]:
    names = pci_names(pci_ids)
    desktop, laptop_models = stable_models(readme)
    supported, experimental, validated = ada_ids(ada_main, ada_headers)
    rows: dict[int, Row] = {}
    zagitta = zagitta_ids(recipes_c)
    in_zagitta = {dev for dev, _c in zagitta}

    def row(dev: int, chip: str, status: str, source: str, switch: str = "") -> Row:
        pchip, name = names.get(dev, ("", ""))
        c = pchip or chip
        return Row(dev, name, c, status, source, switch, _is_laptop(c, name))

    for dev, switch in experimental.items():
        rows[dev] = row(dev, "", "experimental", "ada", switch)
    for dev in sorted(supported):
        if dev in MEASURED:
            rows[dev] = row(dev, "", "measured", "ada")
        elif dev in validated and dev not in rows and dev not in in_zagitta:  # D2: Ampere from Zagitta
            rows[dev] = row(dev, "", "reported", "ada")
    for dev, chip in zagitta:
        if dev in rows:
            continue
        if chip.startswith("AD"):
            # D2: the Ada fork decides for Ada cards; an id only Zagitta lists stays untested
            rows[dev] = row(dev, chip, "untested", "zagitta")
            continue
        pchip, name = names.get(dev, (chip, ""))
        model = _model(name)
        lap = _is_laptop(pchip or chip, name)
        stable = chip.startswith("GA") and model and dev not in NOT_SOLD and "Engineering Sample" not in name \
            and (model in laptop_models if lap else model in desktop)
        rows[dev] = row(dev, chip, "reported" if stable else "untested", "zagitta")
    return sorted(rows.values(), key=lambda r: (STATUSES.index(r.status), r.chip, r.device))


# ----- the Rust table -----
HEADER = """// @generated by python/cfa4_devtools/gpu_unlock_snapshot.py (CFA4-SETTINGS-HW-007 L1); do not edit by hand.
// Facts only: PCI device id, card name (pci.ids), chip, status, source, opt-in switch, laptop flag.
// Sources: Zagitta/gpu-unlock {zagitta}, JustAResearcher/gpu-unlock-ada {ada}, pciutils/pciids {pciids}.

#[rustfmt::skip]
pub(crate) const CARDS: &[Card] = &[
"""


def _rust_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def render(rows: list[Row]) -> str:
    out = HEADER.format(zagitta=PINS["gpu-unlock"][1][:12], ada=PINS["gpu-unlock-ada"][1][:12], pciids=PINS["pciids"][1][:12])
    for r in rows:
        switch = f"Some({_rust_str(r.switch)})" if r.switch else "None"
        out += (f"    Card {{ device: 0x{r.device:04x}, name: {_rust_str(r.name)}, chip: {_rust_str(r.chip)}, status: Status::{r.status.capitalize()}, "
                f"source: Source::{SOURCES[r.source]}, switch: {switch}, laptop: {'true' if r.laptop else 'false'} }},\n")
    return out + "];\n"


ROW_RE = re.compile(r'Card \{ device: 0x([0-9a-f]{4}), name: "((?:[^"\\]|\\.)*)", chip: "([^"]*)", status: Status::(\w+), '
                    r'source: Source::(\w+), switch: (?:Some\("([^"]*)"\)|None), laptop: (true|false) \}')


def parse(text: str) -> list[Row]:
    """The rows of a rendered table (the reverse of ``render``)."""
    back = {v: k for k, v in SOURCES.items()}
    return [Row(int(d, 16), n.replace('\\"', '"').replace("\\\\", "\\"), c, s.lower(), back.get(src, src), sw or "", lap == "true")
            for d, n, c, s, src, sw, lap in ROW_RE.findall(text)]


# ----- fetching (development only) -----
def fetch(dest: Path) -> None:
    for name, (url, commit) in PINS.items():
        target = dest / name
        subprocess.run(["git", "clone", "-q", "--filter=blob:none", "--no-checkout", url, str(target)], check=True)
        subprocess.run(["git", "-C", str(target), "checkout", "-q", commit], check=True)
    (dest / "pci.ids").write_bytes((dest / "pciids" / "pci.ids").read_bytes())


def build_from(src: Path) -> list[Row]:
    z = src / "gpu-unlock"
    a = src / "gpu-unlock-ada" / "kernel" / "gpu_unlock"
    headers = "\n".join(p.read_text(encoding="utf-8", errors="replace") for p in sorted(a.glob("*.h")))
    return build((z / "kernel" / "gpu_unlock" / "recipes.c").read_text(encoding="utf-8", errors="replace"),
                 (z / "README.md").read_text(encoding="utf-8", errors="replace"),
                 (a / "main.c").read_text(encoding="utf-8", errors="replace"), headers,
                 (src / "pci.ids").read_text(encoding="utf-8", errors="replace"))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0] if __doc__ else None)
    ap.add_argument("--sources", type=Path, help="already cloned sources (gpu-unlock, gpu-unlock-ada, pci.ids)")
    ap.add_argument("--check", action="store_true", help="compare with the committed table instead of writing it")
    args = ap.parse_args(argv)
    if args.sources:
        rows = build_from(args.sources)
    else:
        with tempfile.TemporaryDirectory(prefix="cfa4-gpu-unlock-") as tmp:
            fetch(Path(tmp))
            rows = build_from(Path(tmp))
    text = render(rows)
    counts = {s: sum(r.status == s for r in rows) for s in STATUSES}
    print(f"{len(rows)} ids: " + ", ".join(f"{n} {s}" for s, n in counts.items()))
    if args.check:
        same = TABLE.read_text(encoding="utf-8") == text if TABLE.exists() else False
        print("up to date" if same else f"{TABLE} differs")
        return 0 if same else 1
    TABLE.write_text(text, encoding="utf-8")
    print(f"wrote {TABLE}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
