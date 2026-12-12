# SPDX-License-Identifier: GPL-3.0-or-later
"""One project, one plan file (AGENTS.md R1.14b): `scripts/ci/check_plan_index.py`."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path
from types import ModuleType

ROOT = Path(__file__).resolve().parents[2]


def _load() -> ModuleType:
    spec = importlib.util.spec_from_file_location("check_plan_index", ROOT / "scripts/ci/check_plan_index.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["check_plan_index"] = module
    spec.loader.exec_module(module)
    return module


CHECK = _load()

HEADER = "# Tervek\n\n## Projektek\n\n| Projekt | Tervfájl | Állapot | Utolsó jóváhagyás |\n|---|---|---|---|\n"


def _repo(tmp_path: Path, rows: str, pending: str = "", files: dict[str, str] | None = None) -> Path:
    plans = tmp_path / "docs/plans"
    plans.mkdir(parents=True)
    (plans / "README.md").write_text(HEADER + rows + "\n## Összevonandó fájlok\n\n" + pending, encoding="utf-8")
    for name, text in (files or {}).items():
        target = plans / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")
    return tmp_path


ROW_A = "| `CFA4-A-001` | [CFA4-A-001.md](CFA4-A-001.md) | fut | 2026-12-11 |\n"


def test_the_repository_register_is_valid() -> None:
    assert CHECK.check(ROOT) == []


def test_a_registered_plan_file_and_data_folder_pass(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001/meres.json": "{}"})
    assert CHECK.check(root) == []


def test_a_new_stage_file_of_an_existing_project_fails(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001-F2-TERV.md": "x"})
    errors = CHECK.check(root)
    assert len(errors) == 1 and "CFA4-A-001-F2-TERV.md" in errors[0]


def test_markdown_in_a_project_folder_fails(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001/validacio.md": "x"})
    errors = CHECK.check(root)
    assert len(errors) == 1 and "CFA4-A-001/validacio.md" in errors[0]


def test_a_missing_plan_file_fails_unless_the_project_is_still_to_be_merged(tmp_path: Path) -> None:
    assert CHECK.check(_repo(tmp_path / "a", ROW_A)) != []
    row = "| `CFA4-B-001` | [CFA4-B-001.md](CFA4-B-001.md) | összevonandó | – |\n"
    root = _repo(tmp_path / "b", row, "- `CFA4-B-001-1.0.md` → `CFA4-B-001`\n", {"CFA4-B-001-1.0.md": "x"})
    assert CHECK.check(root) == []


def test_unknown_state_and_unknown_project_fail(tmp_path: Path) -> None:
    row = "| `CFA4-A-001` | [CFA4-A-001.md](CFA4-A-001.md) | kész | – |\n"
    root = _repo(tmp_path, row, "- `x.md` → `CFA4-Z-001`\n", {"CFA4-A-001.md": "x", "x.md": "x"})
    errors = " ".join(CHECK.check(root))
    assert "unknown state" in errors and "unregistered project CFA4-Z-001" in errors


def test_the_to_be_merged_list_only_shrinks(tmp_path: Path) -> None:
    row = "| `CFA4-B-001` | [CFA4-B-001.md](CFA4-B-001.md) | összevonandó | – |\n"
    files = {"CFA4-B-001-1.0.md": "x", "CFA4-B-001-MG7-TERV.md": "x"}
    base = HEADER + row + "\n## Összevonandó fájlok\n\n- `CFA4-B-001-1.0.md` → `CFA4-B-001`\n"
    grown = "- `CFA4-B-001-1.0.md` → `CFA4-B-001`\n- `CFA4-B-001-MG7-TERV.md` → `CFA4-B-001`\n"
    root = _repo(tmp_path, row, grown, files)
    errors = CHECK.check(root, base)
    assert len(errors) == 1 and "only shrinks" in errors[0]
