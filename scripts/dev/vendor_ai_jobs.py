#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Vendors the `cfa4-ai-jobs` crate, its `cfa4-ai-runtime-api` dependency and the spatial data
contract `cfa4-spatial-model` from `CFA4-AI_modules` into `vendor/cfa4-ai/`, byte-for-byte from the
pinned upstream commit of each crate, with the provenance ledger `python/cfa4_devtools/dependency_audit.py` verifies (F1-02: no Cargo Git
sources). The spatial contract ledger also carries the SHA-256 of every copied file.

    python3 scripts/dev/vendor_ai_jobs.py /path/to/CFA4-AI_modules

The script reads the pinned commits with `git show` and never builds anything. Copied: the crate
sources and the README. Each crate's Cargo.toml is rewritten: workspace inheritance resolved,
`cfa4-ai-runtime-api` as a local path, `cfa4-audit` as the editor's own crate (the two sources
differ only in a doc link), no test targets. `cfa4-audit` is not vendored: the editor already has
the same crate (`crates/audit`) with one package name in `Cargo.lock`. `cfa4-time` and `cfa4-geom`
are the editor's own crates for the same reason.
"""
from __future__ import annotations

import hashlib
import json
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEST = ROOT / "vendor" / "cfa4-ai"

URL = "https://github.com/ubuntuokos/CFA4-AI_modules"
AI_JOBS_REV = "e9484245725a759fb1ba5c6e889e05d599e3230d"
# CFA4-AI_modules #631 (SMI-1) merge commit
SPATIAL_REV = "49b167b2e2827cad619d144187153e35f5a2d038"
# CFA4-AI_modules #669 (SMI-6) merge commit
SPATIAL_OPS_REV = "971b8c6761d76e61a3644dc846fd7163f784dab7"
# CFA4-AI_modules #690 (SMI-11)
RECON_REV = "dc0f7125a71fc943454ff6222c3666725f9e3b9b"
# CFA4-AI_modules #784 (AGUI-F5) is in this main commit
PROVIDER_REV = "d1fb01cebffa645b861ed67c3d04af2758bd6f96"

# Crates whose ledger also carries a SHA-256 per copied source file. The older snapshots keep the
# Git blob SHA-1 ledger until they are re-pinned.
SHA256_CRATES = {"cfa4-spatial", "cfa4-spatial-model", "cfa4-recon", "cfa4-provider", "cfa4-provider-host", "cfa4-runtime-supervisor"}

# CFA4-AI_modules #679 (AGENTIC-E2)
PMEM_REV = "6f6abd51a7498bceb9bfb3f168b4c2e2dce892f2"

# The pinned commit of each crate; a crate moves to a newer commit without touching the others.
REVS = {
    "cfa4-ai-runtime-api": PROVIDER_REV,
    "cfa4-ai-jobs": AI_JOBS_REV,
    "cfa4-spatial-model": SPATIAL_REV,
    "cfa4-spatial": SPATIAL_OPS_REV,
    "cfa4-recon": RECON_REV,
    "cfa4-runtime-supervisor": PROVIDER_REV,
    "cfa4-provider": PROVIDER_REV,
    "cfa4-provider-host": PROVIDER_REV,
    "cfa4-pmem": PMEM_REV,
}

# name: (upstream crate directory, copied entries, path overrides of workspace dependencies)
CRATES = {
    "cfa4-ai-runtime-api": ("crates/ai-runtime-api", ["src", "README.md"], {}),
    "cfa4-ai-jobs": (
        "crates/ai-jobs",
        ["src", "README.md"],
        {
            "cfa4-ai-runtime-api": {"path": "../cfa4-ai-runtime-api"},
            "cfa4-audit": {"path": "../../../crates/audit"},
        },
    ),
    "cfa4-spatial-model": (
        "crates/spatial-model",
        ["src", "README.md"],
        {
            "cfa4-time": {"path": "../../../crates/time"},
            "cfa4-geom": {"path": "../../../crates/geom"},
        },
    ),
    "cfa4-spatial": (
        "crates/spatial",
        ["src", "README.md"],
        {
            "cfa4-spatial-model": {"path": "../cfa4-spatial-model"},
            "cfa4-time": {"path": "../../../crates/time"},
            "cfa4-geom": {"path": "../../../crates/geom"},
            "cfa4-objtrack": {"path": "../../../crates/objtrack"},
        },
    ),
    "cfa4-recon": (
        "crates/recon",
        ["src", "README.md"],
        {
            "cfa4-spatial-model": {"path": "../cfa4-spatial-model"},
            "cfa4-time": {"path": "../../../crates/time"},
        },
    ),
    "cfa4-runtime-supervisor": ("crates/runtime-supervisor", ["src", "README.md"], {}),
    "cfa4-provider": ("crates/provider", ["src"], {}),
    "cfa4-provider-host": (
        "crates/provider-host",
        ["src"],
        {
            "cfa4-provider": {"path": "../cfa4-provider"},
            "cfa4-ai-runtime-api": {"path": "../cfa4-ai-runtime-api"},
            "cfa4-runtime-supervisor": {"path": "../cfa4-runtime-supervisor"},
            "cfa4-sandbox": {"path": "../../../crates/sandbox"},
        },
    ),
    "cfa4-pmem": ("crates/pmem", ["src", "README.md"], {}),
}

AI_JOBS_USE = "Used only by cfa4-engine for the ApprovalPort adapter (CFA4-AI-JOBS-001 WP5, D-I)."
PROVIDER_USE = "Used by cfa4-engine and cfa4-provider-host for the local AI servers (CFA4-AG-UI-INTEGRATION-001 F5)."
# Which local paths replace workspace dependencies, and what uses the crate.
NOTES = {
    "cfa4-ai-runtime-api": ("cfa4-ai-runtime-api and cfa4-audit", AI_JOBS_USE),
    "cfa4-ai-jobs": ("cfa4-ai-runtime-api and cfa4-audit", AI_JOBS_USE),
    "cfa4-spatial-model": (
        "cfa4-time and cfa4-geom",
        "Used only by cfa4-engine for the spatial analysis (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-2).",
    ),
    "cfa4-spatial": (
        "cfa4-spatial-model, cfa4-time, cfa4-geom and cfa4-objtrack",
        "Used only by cfa4-engine for the spatial analysis (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-4, SMI-7).",
    ),
    "cfa4-recon": (
        "cfa4-spatial-model and cfa4-time",
        "Used only by cfa4-engine for the reconstruction commands (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-13).",
    ),
    "cfa4-runtime-supervisor": ("no workspace crate", PROVIDER_USE),
    "cfa4-provider": ("no workspace crate", PROVIDER_USE),
    "cfa4-provider-host": ("cfa4-provider, cfa4-ai-runtime-api, cfa4-runtime-supervisor and cfa4-sandbox", PROVIDER_USE),
    "cfa4-pmem": (
        "",
        "Used only by cfa4-store for the project memory (CFA4-AGENTIC-INTELLIGENCE-001 E2).",
    ),
}


def git(repo: Path, *args: str) -> bytes:
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True).stdout


def blob(data: bytes) -> str:
    return hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest()


def toml_value(v: object) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return str(v)
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, list):
        return "[" + ", ".join(toml_value(x) for x in v) + "]"
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{k} = {toml_value(x)}" for k, x in v.items()) + " }"
    raise TypeError(v)


def manifest(name: str, original: dict, workspace: dict) -> str:
    """The adapted Cargo.toml: workspace fields resolved, local path deps, no test targets."""
    rev, local = REVS[name], NOTES[name][0]
    pkg_ws = workspace["package"]
    pkg = {k: (pkg_ws[k] if v == {"workspace": True} else v) for k, v in original["package"].items()}
    pkg["repository"] = URL
    pkg["publish"] = False
    lines = [f"# Vendored by scripts/dev/vendor_ai_jobs.py from {URL} @ {rev}.",
             f"# Adapted: workspace fields resolved, {local} are local paths," if local else "# Adapted: workspace fields resolved,",
             "# test targets and workspace lints dropped.", "[package]"]
    lines += [f"{k} = {toml_value(v)}" for k, v in pkg.items()]
    dep_ws = workspace["dependencies"]
    lines += ["", "[dependencies]"]
    for dep, spec in original.get("dependencies", {}).items():
        if dep in CRATES[name][2]:
            lines.append(f"{dep} = {toml_value(CRATES[name][2][dep])}")
        elif isinstance(spec, dict) and spec.get("workspace") is True:
            base, extra = dep_ws[dep], spec.get("features", [])
            spec = dict(base) if isinstance(base, dict) else {"version": base}
            if extra:  # a member adds its features to the workspace's
                spec["features"] = [*spec.get("features", []), *extra]
            lines.append(f"{dep} = {toml_value(spec)}")
        else:
            lines.append(f"{dep} = {toml_value(spec)}")
    if original.get("features"):
        lines += ["", "[features]"] + [f"{k} = {toml_value(v)}" for k, v in original["features"].items()]
    # Third-party code is not linted by CFA4's gates: its own lint attributes stay as upstream wrote them.
    lines += ["", "[lints.rust]", 'unknown_lints = "allow"', "",
              "[lints.clippy]", 'all = { level = "allow", priority = -1 }']
    return "\n".join(lines) + "\n"


def vendor(name: str, checkout: Path) -> None:
    crate_dir, entries, _ = CRATES[name]
    rev, (local, use) = REVS[name], NOTES[name]
    workspace = tomllib.loads(git(checkout, "show", f"{rev}:Cargo.toml").decode())["workspace"]
    out = DEST / name
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    files: dict[str, str] = {}
    sha256: dict[str, str] = {}
    listing = git(checkout, "ls-tree", "-r", "--name-only", rev).decode().splitlines()
    for path in listing:
        if not path.startswith(crate_dir + "/"):
            continue
        top = path[len(crate_dir) + 1:].split("/", 1)[0]
        if top not in entries:
            continue
        data = git(checkout, "show", f"{rev}:{path}")
        rel = path[len(crate_dir) + 1:]
        target = out / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        files[rel] = blob(data)
        if name in SHA256_CRATES:
            sha256[rel] = hashlib.sha256(data).hexdigest()
    original_bytes = git(checkout, "show", f"{rev}:{crate_dir}/Cargo.toml")
    (out / "Cargo.toml").write_text(manifest(name, tomllib.loads(original_bytes.decode()), workspace), encoding="utf-8")
    ledger = {
        "source_repository": URL,
        "source_commit": rev,
        "original_crate_manifest_blob_sha1": blob(original_bytes),
        "note": "Sources and README copied byte-for-byte from the pinned upstream commit by "
                "scripts/dev/vendor_ai_jobs.py; Cargo.toml adapted (workspace fields resolved, "
                + (f"{local} as local paths, " if local else "") + f"no test targets). {use}",
        "files": dict(sorted(files.items())),
    }
    if name in SHA256_CRATES:
        ledger["sha256"] = dict(sorted(sha256.items()))
    (out / "SOURCE_MANIFEST.json").write_text(json.dumps(ledger, indent=2) + "\n", encoding="utf-8")
    for rel, expected in sha256.items():
        if hashlib.sha256((out / rel).read_bytes()).hexdigest() != expected:
            raise SystemExit(f"{name}: {rel}: written SHA-256 differs")
    print(f"{name}: {len(files)} files from {URL} @ {rev}")


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__.strip().splitlines()[4], file=sys.stderr)
        return 2
    checkout = Path(sys.argv[1])
    if not (checkout / ".git").exists():
        print(f"missing checkout: {checkout}", file=sys.stderr)
        return 1
    if not all(re.fullmatch(r"[0-9a-f]{40}", rev) for rev in REVS.values()):
        return 1
    for name in CRATES:
        vendor(name, checkout)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
