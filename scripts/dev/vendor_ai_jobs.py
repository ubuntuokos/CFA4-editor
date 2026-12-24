#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Vendors the `cfa4-ai-jobs` crate and its `cfa4-ai-runtime-api` dependency from
`CFA4-AI_modules` into `vendor/cfa4-ai/`, byte-for-byte from a pinned upstream commit, with the
provenance ledger `python/cfa4_devtools/dependency_audit.py` verifies (F1-02: no Cargo Git
sources).

    python3 scripts/dev/vendor_ai_jobs.py /path/to/CFA4-AI_modules

The script reads the pinned commit with `git show` and never builds anything. Copied: the crate
sources and the README. Each crate's Cargo.toml is rewritten: workspace inheritance resolved,
`cfa4-ai-runtime-api` as a local path, `cfa4-audit` as the editor's own crate (the two sources
differ only in a doc link), no test targets. `cfa4-audit` is not vendored: the editor already has
the same crate (`crates/audit`) with one package name in `Cargo.lock`.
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
REV = "e9484245725a759fb1ba5c6e889e05d599e3230d"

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
    pkg_ws = workspace["package"]
    pkg = {k: (pkg_ws[k] if v == {"workspace": True} else v) for k, v in original["package"].items()}
    pkg["repository"] = URL
    pkg["publish"] = False
    lines = [f"# Vendored by scripts/dev/vendor_ai_jobs.py from {URL} @ {REV}.",
             "# Adapted: workspace fields resolved, cfa4-ai-runtime-api and cfa4-audit are local paths,",
             "# test targets and workspace lints dropped.", "[package]"]
    lines += [f"{k} = {toml_value(v)}" for k, v in pkg.items()]
    dep_ws = workspace["dependencies"]
    lines += ["", "[dependencies]"]
    for dep, spec in original.get("dependencies", {}).items():
        if dep in CRATES[name][2]:
            lines.append(f"{dep} = {toml_value(CRATES[name][2][dep])}")
        elif isinstance(spec, dict) and spec.get("workspace") is True:
            base = dep_ws[dep]
            spec = dict(base) if isinstance(base, dict) else {"version": base}
            lines.append(f"{dep} = {toml_value(spec)}")
        else:
            lines.append(f"{dep} = {toml_value(spec)}")
    if original.get("features"):
        lines += ["", "[features]"] + [f"{k} = {toml_value(v)}" for k, v in original["features"].items()]
    # Third-party code is not linted by CFA4's gates: its own lint attributes stay as upstream wrote them.
    lines += ["", "[lints.rust]", 'unknown_lints = "allow"', "",
              "[lints.clippy]", 'all = { level = "allow", priority = -1 }']
    return "\n".join(lines) + "\n"


def vendor(name: str, checkout: Path, workspace: dict) -> None:
    crate_dir, entries, _ = CRATES[name]
    out = DEST / name
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    files: dict[str, str] = {}
    listing = git(checkout, "ls-tree", "-r", "--name-only", REV).decode().splitlines()
    for path in listing:
        if not path.startswith(crate_dir + "/"):
            continue
        top = path[len(crate_dir) + 1:].split("/", 1)[0]
        if top not in entries:
            continue
        data = git(checkout, "show", f"{REV}:{path}")
        target = out / path[len(crate_dir) + 1:]
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        files[path[len(crate_dir) + 1:]] = blob(data)
    original_bytes = git(checkout, "show", f"{REV}:{crate_dir}/Cargo.toml")
    (out / "Cargo.toml").write_text(manifest(name, tomllib.loads(original_bytes.decode()), workspace), encoding="utf-8")
    ledger = {
        "source_repository": URL,
        "source_commit": REV,
        "original_crate_manifest_blob_sha1": blob(original_bytes),
        "note": "Sources and README copied byte-for-byte from the pinned upstream commit by "
                "scripts/dev/vendor_ai_jobs.py; Cargo.toml adapted (workspace fields resolved, "
                "cfa4-ai-runtime-api and cfa4-audit as local paths, no test targets). Used only by "
                "cfa4-engine for the ApprovalPort adapter (CFA4-AI-JOBS-001 WP5, D-I).",
        "files": dict(sorted(files.items())),
    }
    (out / "SOURCE_MANIFEST.json").write_text(json.dumps(ledger, indent=2) + "\n", encoding="utf-8")
    print(f"{name}: {len(files)} files from {URL} @ {REV}")


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__.strip().splitlines()[4], file=sys.stderr)
        return 2
    checkout = Path(sys.argv[1])
    if not (checkout / ".git").exists():
        print(f"missing checkout: {checkout}", file=sys.stderr)
        return 1
    if not re.fullmatch(r"[0-9a-f]{40}", REV):
        return 1
    workspace = tomllib.loads(git(checkout, "show", f"{REV}:Cargo.toml").decode())["workspace"]
    for name in CRATES:
        vendor(name, checkout, workspace)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
