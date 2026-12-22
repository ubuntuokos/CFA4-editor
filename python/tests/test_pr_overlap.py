"""CFA4-DEV-AI-ORCHESTRATION-001 F3 (GAP-C2): the read-only PR overlap warning, without network access."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location("pr_overlap", ROOT / "scripts" / "dev" / "pr_overlap.py")
assert _spec is not None and _spec.loader is not None
OV = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = OV
_spec.loader.exec_module(OV)


def test_overlap_lists_only_files_two_prs_change() -> None:
    found = OV.overlaps({1: {"a.rs", "b.rs"}, 2: {"b.rs", "c.rs"}, 3: {"c.rs"}})
    assert found == {"b.rs": [1, 2], "c.rs": [2, 3]}


def test_no_overlap_gives_empty() -> None:
    assert OV.overlaps({1: {"a"}, 2: {"b"}}) == {}


@pytest.mark.parametrize(
    "path", ["Cargo.toml", "Cargo.lock", "i18n/hu.tsv", "docs/qt-parity.md", "crates/codecs/src/lib.rs"]
)
def test_shared_files_are_marked(path: str) -> None:
    assert OV.is_shared(path)


def test_ordinary_file_is_not_shared() -> None:
    assert not OV.is_shared("crates/engine/src/lib.rs")


def test_report_filters_to_one_pr_and_marks_shared() -> None:
    lines = OV.report({"Cargo.lock": [1, 2], "x.rs": [2, 3]}, only=1)
    assert lines == ["Cargo.lock: #1, #2 [közös fájl, coordination §2.5]"]


def _patch(monkeypatch: pytest.MonkeyPatch, files: dict[int, set[str]]) -> None:
    monkeypatch.setattr(OV, "open_prs", lambda repo: list(files))
    monkeypatch.setattr(OV, "pr_files", lambda repo, n: files[n])


def test_main_warns_but_exits_zero(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    _patch(monkeypatch, {1: {"Cargo.toml"}, 2: {"Cargo.toml"}})
    assert OV.main([]) == 0
    assert "Cargo.toml: #1, #2" in capsys.readouterr().out


def test_main_fail_flag_exits_one(monkeypatch: pytest.MonkeyPatch) -> None:
    _patch(monkeypatch, {1: {"a"}, 2: {"a"}})
    assert OV.main(["--fail-on-overlap"]) == 1


def test_main_no_overlap_message(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    _patch(monkeypatch, {1: {"a"}, 2: {"b"}})
    assert OV.main([]) == 0
    assert "Nincs átfedés" in capsys.readouterr().out


def test_github_error_never_blocks(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    def boom(repo: str) -> list[int]:
        raise RuntimeError("no network")

    monkeypatch.setattr(OV, "open_prs", boom)
    assert OV.main(["--fail-on-overlap"]) == 0
    assert "nincs jelzés" in capsys.readouterr().err
