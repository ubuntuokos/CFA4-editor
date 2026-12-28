# SPDX-License-Identifier: GPL-3.0-or-later
"""One project, one plan file (AGENTS.md R1.14b): `scripts/ci/check_plan_index.py`."""

from __future__ import annotations

import importlib.util
import sys
import subprocess
from pathlib import Path
from types import ModuleType

import pytest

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
ROW_B = "| `CFA4-B-001` | még nincs | összevonandó | – |\n"


def _pending(*paths: str, pid: str = "CFA4-B-001") -> str:
    return "".join(f"- [`{p}`]({p}) → `{pid}`\n" for p in paths)


def test_the_repository_register_is_valid() -> None:
    assert CHECK.check(ROOT) == []


def test_a_registered_plan_file_and_data_folder_pass(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001/meres.json": "{}"})
    assert CHECK.check(root) == []


def test_a_new_stage_file_of_an_existing_project_fails(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001-F2-TERV.md": "x"})
    errors = CHECK.check(root)
    assert len(errors) == 1 and "CFA4-A-001-F2-TERV.md" in errors[0]
    # The message also says how a new, owner-approved project is registered.
    assert "docs/plans/README.md" in errors[0] and "approval" in errors[0]


def test_markdown_in_a_project_folder_fails(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001/validacio.md": "x"})
    errors = CHECK.check(root)
    assert len(errors) == 1 and "CFA4-A-001/validacio.md" in errors[0]


def test_a_missing_plan_file_fails_unless_the_project_is_still_to_be_merged(tmp_path: Path) -> None:
    assert CHECK.check(_repo(tmp_path / "a", ROW_A)) != []
    root = _repo(tmp_path / "b", ROW_B, _pending("CFA4-B-001-1.0.md"), {"CFA4-B-001-1.0.md": "x"})
    assert CHECK.check(root) == []



def test_a_canonical_in_plans_project_needs_no_local_plan_file(tmp_path: Path) -> None:
    """AGENTS.md R1.14d: a plan that lives only in CFA4-Plans may be missing here."""
    row = "| `CFA4-C-001` | [CFA4-Plans](https://example.invalid/CFA4-C-001.md) | kanonikus-plans | – |\n"
    assert CHECK.check(_repo(tmp_path, row)) == []
    assert CHECK.check(_repo(tmp_path / "x", row.replace("kanonikus-plans", "fut"))) != []

def test_unknown_state_and_unknown_project_fail(tmp_path: Path) -> None:
    row = "| `CFA4-A-001` | [CFA4-A-001.md](CFA4-A-001.md) | kész | – |\n"
    root = _repo(tmp_path, row, _pending("x.md", pid="CFA4-Z-001"), {"CFA4-A-001.md": "x", "x.md": "x"})
    errors = " ".join(CHECK.check(root))
    assert "unknown state" in errors and "unregistered project CFA4-Z-001" in errors


def test_a_pending_link_must_point_to_its_own_path(tmp_path: Path) -> None:
    pending = "- [`CFA4-B-001-1.0.md`](masik.md) → `CFA4-B-001`\n"
    root = _repo(tmp_path, ROW_B, pending, {"CFA4-B-001-1.0.md": "x"})
    assert any("points to masik.md" in e for e in CHECK.check(root))


def test_the_to_be_merged_list_only_shrinks(tmp_path: Path) -> None:
    files = {"CFA4-B-001-1.0.md": "x", "CFA4-B-001-MG7-TERV.md": "x"}
    base_text = HEADER + ROW_B + "\n## Összevonandó fájlok\n\n" + _pending("CFA4-B-001-1.0.md")
    root = _repo(tmp_path, ROW_B, _pending("CFA4-B-001-1.0.md", "CFA4-B-001-MG7-TERV.md"), files)
    errors = CHECK.check(root, CHECK.Base(register=base_text, files=set(files)))
    assert len(errors) == 1 and "only shrinks" in errors[0]


def test_a_base_register_in_the_first_format_is_read(tmp_path: Path) -> None:
    files = {"CFA4-B-001-1.0.md": "x"}
    base_text = HEADER + ROW_B + "\n## Összevonandó fájlok\n\n- `CFA4-B-001-1.0.md` → `CFA4-B-001`\n"
    root = _repo(tmp_path, ROW_B, _pending("CFA4-B-001-1.0.md"), files)
    assert CHECK.check(root, CHECK.Base(register=base_text, files=set(files))) == []
    # The first format stays invalid in the register itself.
    root = _repo(tmp_path / "new", ROW_B, "- `CFA4-B-001-1.0.md` → `CFA4-B-001`\n", files)
    assert any("expected" in e for e in CHECK.check(root))


def test_a_single_file_project_may_be_regrouped_under_its_project(tmp_path: Path) -> None:
    files = {"CFA4-B-001-1.0.md": "x", "CFA4-B-001-MG7-TERV.md": "x"}
    lone = "| `CFA4-B-001-MG7-TERV` | [CFA4-B-001-MG7-TERV.md](CFA4-B-001-MG7-TERV.md) | nincs megadva | – |\n"
    base_text = HEADER + ROW_B + lone + "\n## Összevonandó fájlok\n\n" + _pending("CFA4-B-001-1.0.md")
    root = _repo(tmp_path, ROW_B, _pending("CFA4-B-001-1.0.md", "CFA4-B-001-MG7-TERV.md"), files)
    assert CHECK.check(root, CHECK.Base(register=base_text, files=set(files))) == []


def test_a_folder_still_to_be_merged_takes_no_new_text(tmp_path: Path) -> None:
    files = {"CFA4-B-001/regi.md": "x", "CFA4-B-001/uj-validacio.md": "x", "CFA4-B-001/adat.json": "{}"}
    root = _repo(tmp_path, ROW_B, _pending("CFA4-B-001/"), files)
    base = CHECK.Base(register=None, files={"CFA4-B-001/regi.md"})
    errors = CHECK.check(root, base)
    assert len(errors) == 1 and "CFA4-B-001/uj-validacio.md" in errors[0]
    assert CHECK.check(root) == []


def _git(root: Path, *args: str) -> None:
    subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)


def _exceptions(root: Path, body: str) -> str:
    text = f"# Kivételek\n\n## Kivételek\n\n{body}"
    (root / "docs/coordination-exceptions.md").write_text(text, encoding="utf-8")
    return text


def test_a_valid_owner_exception_makes_the_check_green(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001-F2-TERV.md": "x"})
    text = _exceptions(root, "- #42 | indok | https://github.com/o/r/pull/42#issuecomment-1, 2026-12-17 10:00 | 2026-12-18 10:00\n")
    now = CHECK.datetime(2026, 12, 17, 12, 0, tzinfo=CHECK.TIMEZONE)
    errors, active = CHECK.valid_exceptions(text, "cfa4-plan-index", 42, now)
    assert errors == [] and len(active) == 1
    assert CHECK.valid_exceptions(text, "cfa4-plan-index", 43, now) == ([], [])


def test_an_expired_exception_is_not_valid(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    text = _exceptions(root, "- #42/cfa4-plan-index | indok | 2026-12-17 10:00 | 2026-12-17 11:00\n")
    now = CHECK.datetime(2026, 12, 17, 12, 0, tzinfo=CHECK.TIMEZONE)
    assert CHECK.valid_exceptions(text, "cfa4-plan-index", 42, now) == ([], [])
    early = CHECK.datetime(2026, 12, 17, 10, 30, tzinfo=CHECK.TIMEZONE)
    assert len(CHECK.valid_exceptions(text, "cfa4-plan-index", 42, early)[1]) == 1


def test_a_check_name_exception_is_valid_and_a_typo_is_an_error(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    text = _exceptions(
        root,
        "- cfa4-plan-index | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n"
        "- #42 | indok | 2026-12-17 10:00 | nem-datum\n",
    )
    now = CHECK.datetime(2026, 12, 17, 12, 0, tzinfo=CHECK.TIMEZONE)
    errors, active = CHECK.valid_exceptions(text, "cfa4-plan-index", 42, now)
    assert len(active) == 1 and any("nem-datum" in e for e in errors)


def test_an_exception_for_another_check_does_not_match(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    text = _exceptions(
        root,
        "- cargo-check | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n"
        "- #42/cargo-check | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n",
    )
    now = CHECK.datetime(2026, 12, 17, 12, 0, tzinfo=CHECK.TIMEZONE)
    assert CHECK.valid_exceptions(text, "cfa4-plan-index", 42, now) == ([], [])


def test_a_pr_scoped_exception_needs_a_known_matching_pr(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    text = _exceptions(
        root,
        "- #42 | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n"
        "- #42/cfa4-plan-index | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n"
        "- cfa4-plan-index | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n",
    )
    now = CHECK.datetime(2026, 12, 17, 12, 0, tzinfo=CHECK.TIMEZONE)
    # Without a known PR only the general check-name entry counts.
    _errors, active = CHECK.valid_exceptions(text, "cfa4-plan-index", None, now)
    assert [e.target for e in active] == ["cfa4-plan-index"]
    _errors, active = CHECK.valid_exceptions(text, "cfa4-plan-index", 42, now)
    assert len(active) == 3


def test_an_expiry_compares_utc_instants_across_the_dst_fall_back(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    # 2027-10-31 02:30 Budapest happens twice; the expiry is the first occurrence (00:30 UTC).
    text = _exceptions(root, "- cfa4-plan-index | indok | 2026-12-17 10:00 | 2027-10-31 02:30\n")
    before = CHECK.datetime(2027, 10, 30, 12, 0, tzinfo=CHECK.TIMEZONE)
    assert len(CHECK.valid_exceptions(text, "cfa4-plan-index", 42, before)[1]) == 1
    first_pass_after = CHECK.datetime(2027, 10, 31, 2, 45, tzinfo=CHECK.TIMEZONE, fold=0)
    assert CHECK.valid_exceptions(text, "cfa4-plan-index", 42, first_pass_after) == ([], [])
    second_pass = CHECK.datetime(2027, 10, 31, 2, 15, tzinfo=CHECK.TIMEZONE, fold=1)
    assert CHECK.valid_exceptions(text, "cfa4-plan-index", 42, second_pass) == ([], [])


def test_an_expiry_below_year_one_is_inactive_and_skipped(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    text = _exceptions(
        root,
        "- cfa4-plan-index | indok | 2026-12-17 10:00 | 0001-01-01 00:00\n"
        "- #42/cfa4-plan-index | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n",
    )
    now = CHECK.datetime(2026, 12, 17, 12, 0, tzinfo=CHECK.TIMEZONE)
    errors, active = CHECK.valid_exceptions(text, "cfa4-plan-index", 42, now)
    assert errors == [] and [e.target for e in active] == ["#42/cfa4-plan-index"]


def test_a_target_with_a_slash_needs_a_check_name(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    text = _exceptions(root, "- #42/ | indok | 2026-12-17 10:00 | 2026-12-18 10:00\n")
    now = CHECK.datetime(2026, 12, 17, 12, 0, tzinfo=CHECK.TIMEZONE)
    errors, active = CHECK.valid_exceptions(text, "cfa4-plan-index", 42, now)
    assert active == [] and any("#42/" in e for e in errors)


def test_an_exception_in_the_pr_file_does_not_count(tmp_path: Path) -> None:
    body = "- #42 | indok | 2026-12-17 10:00 | 2099-01-01 10:00\n"
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    _exceptions(root, body)
    _git(root, "init", "-q")
    _git(root, "add", "docs/plans/README.md", "docs/plans/CFA4-A-001.md")
    _git(root, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "base")
    (root / "docs/plans/CFA4-A-001-F2-TERV.md").write_text("x", encoding="utf-8")
    assert CHECK.main(["--root", str(root), "--base", "HEAD", "--pr", "42"]) == 1


def test_a_base_exception_makes_the_check_green(tmp_path: Path) -> None:
    body = "- #42 | indok | 2026-12-17 10:00 | 2099-01-01 10:00\n"
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    _exceptions(root, body)
    _git(root, "init", "-q")
    _git(root, "add", "docs/coordination-exceptions.md", "docs/plans/README.md", "docs/plans/CFA4-A-001.md")
    _git(root, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "base")
    (root / "docs/plans/CFA4-A-001-F2-TERV.md").write_text("x", encoding="utf-8")
    assert CHECK.main(["--root", str(root), "--base", "HEAD", "--pr", "42"]) == 0


def test_without_base_no_exception_is_applied(tmp_path: Path) -> None:
    body = "- #42 | indok | 2026-12-17 10:00 | 2099-01-01 10:00\n"
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x", "CFA4-A-001-F2-TERV.md": "x"})
    _exceptions(root, body)
    assert CHECK.main(["--root", str(root), "--pr", "42"]) == 1


def test_the_pr_number_from_a_merge_group_event(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    event = tmp_path / "event.json"
    monkeypatch.setenv("GITHUB_EVENT_PATH", str(event))
    event.write_text(
        '{"merge_group": {"head_ref": "refs/heads/gh-readonly-queue/main/pr-918-3c183d06"}}', encoding="utf-8"
    )
    assert CHECK._pr_from_event() == 918
    # A group with more than one PR does not give a single PR number.
    event.write_text(
        '{"merge_group": {"head_ref": "refs/heads/gh-readonly-queue/main/pr-1-abc/pr-2-def"}}', encoding="utf-8"
    )
    assert CHECK._pr_from_event() is None


def test_a_base_that_names_no_commit_is_an_error(tmp_path: Path) -> None:
    root = _repo(tmp_path, ROW_A, files={"CFA4-A-001.md": "x"})
    _git(root, "init", "-q")
    _git(root, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "base")
    assert isinstance(CHECK.load_base(root, "nincs-ilyen-ref"), str)
    first = CHECK.load_base(root, "HEAD")
    assert isinstance(first, CHECK.Base) and first.register is None and first.exceptions is None
    assert CHECK.main(["--root", str(root), "--base", "nincs-ilyen-ref"]) == 2
