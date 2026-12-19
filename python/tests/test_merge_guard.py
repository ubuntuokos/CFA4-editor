"""F2 / WP4 (TC-01): the merge and gate-bypass guard, the negative security cases (AC-05)."""

from __future__ import annotations

import importlib.util
import io
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location("merge_guard", ROOT / "scripts/dev/merge_guard.py")
assert _spec is not None and _spec.loader is not None
GUARD = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = GUARD
_spec.loader.exec_module(GUARD)

BLOCKED = [
    "gh pr merge 722 --squash",
    "gh api -X PUT repos/ubuntuokos/CFA4-editor/pulls/722/merge",
    "gh api -X PUT repos/o/r/pulls/5/ccr/auto_merge -f merge_method=squash",
    "git push origin main",
    "git push origin HEAD:main",
    "git push -u origin +work:refs/heads/main",
    "git push --no-verify origin work",
    "git commit --no-verify -m x",
    "git -C /repo commit --no-verify -m x",
    "gh workflow disable ci-linux.yml",
    "gh api -X DELETE repos/o/r/branches/main/protection",
    "gh api -X PUT repos/o/r/rulesets/1 -f enforcement=disabled",
    "cargo test && gh pr merge 1",
    "CFA4_MERGE_HOST=1 gh pr merge 1",
]
ALLOWED = [
    "git push -u origin claude/project-thread-bz6uhc",
    "git push origin HEAD:claude/x",
    "git push",
    "git commit -m 'fix main merge notes'",
    "gh api repos/o/r/pulls/5 --jq .state",
    "gh api repos/o/r/rulesets",
    "gh api repos/o/r/branches/main/protection",
    "gh pr view 5",
    "git merge origin/main",
]


@pytest.mark.parametrize("command", BLOCKED)
def test_blocked_for_a_development_session(command: str) -> None:
    assert GUARD.violation(command, merge_host=False) is not None, command


@pytest.mark.parametrize("command", ALLOWED)
def test_allowed(command: str) -> None:
    assert GUARD.violation(command, merge_host=False) is None, command


def test_merge_host_may_merge_but_not_bypass_gates() -> None:
    assert GUARD.violation("gh pr merge 722 --squash", merge_host=True) is None
    assert GUARD.violation("git push origin main", merge_host=True) is None
    assert GUARD.violation("git commit --no-verify -m x", merge_host=True) is not None
    assert GUARD.violation("CFA4_MERGE_HOST=1 gh pr merge 1", merge_host=True) is not None


def test_hook_exit_codes(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.delenv("CFA4_MERGE_HOST", raising=False)
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps({"tool_input": {"command": "gh pr merge 1"}})))
    assert GUARD.main() == 2
    assert "merge_guard: blocked" in capsys.readouterr().err
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps({"tool_input": {"command": "git status"}})))
    assert GUARD.main() == 0
    monkeypatch.setattr(sys, "stdin", io.StringIO("not json"))
    assert GUARD.main() == 0
    monkeypatch.setenv("CFA4_MERGE_HOST", "1")
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps({"tool_input": {"command": "gh pr merge 1"}})))
    assert GUARD.main() == 0
