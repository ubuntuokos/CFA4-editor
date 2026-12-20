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
    "git commit --allow-empty --allow-empty-message -m '' --no-verify",
    "echo \\>& gh pr merge 1",
    "echo \\<& gh pr merge 1",
    "gh api graphql -f query='mutation { mergePullRequest(input:{pullRequestId:\"X\"}) { clientMutationId } }'",
    "gh api graphql -f query='mutation { enablePullRequestAutoMerge(input:{pullRequestId:\"X\"}) { clientMutationId } }'",
    "gh api graphql -F query=@merge.graphql",
    "gh api graphql --input q.json",
    "gh api graphql -f query='mutation { deleteBranchProtectionRule(input:{branchProtectionRuleId:\"X\"}) { clientMutationId } }'",
    'echo "$( (printf ok); gh pr merge 1)"',
    "2>&1 gh pr merge 1",
    ">&2 gh pr merge 1",
    "1>&- git push origin main",
    "&> /tmp/x gh pr merge 1",
    "ls 2>&1 && gh pr merge 1",
    "ls &> /tmp/x & gh pr merge 1",
    "command -- gh pr merge 1",
    "exec -- gh pr merge 1",
    "time -p gh pr merge 1",
    "exec -a x gh pr merge 1",
    "wget --method=PUT https://api.github.com/repos/o/r/pulls/1/merge",
    "gh api -X PUT repos/o/r/pulls/5/merge-async",
    "2>/tmp/m.log gh pr merge 1",
    "> /tmp/m.log gh pr merge 1",
    'echo "don\'t $(gh pr merge 1)"',
    "echo \"$(printf '%s' ')'; gh pr merge 1)\"",
    "if true; then gh pr merge 1; fi",
    "for i in 1; do git push origin main; done",
    "echo ok # comment\ngh pr merge 1",
    "sudo -u root git push origin main",
    "nice -n 5 gh pr merge 1",
    "bash -ce 'gh pr merge 1'",
    "bash -ec 'gh pr merge 1'",
    "eval 'git push origin main'",
    "curl -XPUT https://api.github.com/repos/o/r/pulls/5/merge",
    "curl -X PUT https://api.github.com/repos/o/r/pulls/5/merge https://example.com/",
    "curl -X PUT https://example.com/ https://api.github.com/repos/o/r/pulls/5/merge",
    "gh api repos/o/r/rulesets -fname=test",
    "gh api repos/o/r/rulesets -Fname=test",
    "git commit -nm x",
    "git commit --no-verify",
    "git --git-dir /r/.git push origin main",
    "git --work-tree /w push origin main",
    "git status | git push origin main",
    "git status & git push origin main",
    "git push --all origin",
    "git push --mirror origin",
    "git commit -n -m x",
    "git commit -nm x",
    "gh api --method=DELETE repos/o/r/branches/main/protection",
    "gh api -XPUT repos/o/r/pulls/5/merge",
    "gh api repos/o/r/pulls/5/merge --field merge_method=squash",
    "gh api repos/o/r/rulesets/1 --raw-field enforcement=disabled",
    'bash -c "git push origin main"',
    "sh -c 'git commit --no-verify -m x'",
    'bash -c "gh api -X PUT repos/o/r/pulls/5/merge"',
    "curl -X PUT https://api.github.com/repos/o/r/pulls/5/merge",
    "gh pr --repo o/r merge 5",
    "gh --repo o/r pr merge 5",
    "gh workflow --repo o/r disable ci-linux.yml",
    "env CFA4_MERGE_HOST=1 gh pr merge 1",
    "export CFA4_MERGE_HOST=1",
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
    'echo "$(gh pr merge 1)"',
    'git commit -m "$(git push origin main)"',
    "echo `gh pr merge 1`",
    'echo "$(echo "$(gh pr merge 1)")"',
    "sudo -u root gh pr merge 1",
    "timeout 5 gh pr merge 1",
    "if true; then sudo -u root gh pr merge 1; fi",
]
ALLOWED = [
    "printf '%s\\n' '' gh pr merge 1",
    "gh api graphql -f query='query { viewer { login } }'",
    "gh pr view 1 2>&1",
    "echo hi >&2",
    "ls &> /tmp/x",
    "command -v gh",
    "echo \"'\" '$(gh pr merge 1)'",
    "wget --method=GET https://api.github.com/repos/o/r/pulls/1/merge",
    "git commit --allow-empty -m '-n'",
    "git commit -m '-n' --allow-empty",
    "gh api -X GET repos/o/r/rulesets -fper_page=100",
    "echo a#b",
    "git log --oneline -n 5",
    "gh api -X GET repos/o/r/rulesets -f per_page=100",
    "gh api repos/o/r/pulls/5/merge",
    "printenv CFA4_MERGE_HOST",
    "grep CFA4_MERGE_HOST scripts/dev/merge_guard.py",
    "git commit -m 'document gh pr merge'",
    "git commit -m 'git push origin main is blocked'",
    "echo 'gh workflow disable' > /tmp/x",
    "git push origin HEAD",
    "git push --force-with-lease origin claude/x",
    "git status | grep main",
    "curl https://api.github.com/repos/o/r/pulls/5/merge",
    "bash -c 'git status'",
    "git push -u origin claude/project-thread-bz6uhc",
    "git push origin HEAD:claude/x",
    "git push",
    "git push origin",
    "git commit -m 'fix main merge notes'",
    "gh api repos/o/r/pulls/5 --jq .state",
    "gh api repos/o/r/rulesets",
    "gh api repos/o/r/branches/main/protection",
    "gh pr view 5",
    "git merge origin/main",
    "printf '%s\\n' gh pr merge 1",
    "echo gh pr merge 1",
    "grep -r 'git push origin main' docs",
    "git commit -m '$(date)'",
    "echo '$(gh pr merge 1)'",
]


@pytest.fixture(autouse=True)
def _feature_branch(monkeypatch: pytest.MonkeyPatch) -> None:
    """Tests do not depend on the branch the test run happens to be on."""
    monkeypatch.setattr(GUARD, "_current_branch", lambda repo, cwd: "claude/project-thread-bz6uhc")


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


def test_too_deep_nesting_is_blocked() -> None:
    import shlex

    command = "git push origin main"
    for _ in range(6):
        command = "bash -c " + shlex.quote(command)
    assert GUARD.violation(command, merge_host=False) is not None
    assert GUARD.violation("bash -c " + shlex.quote("git status"), merge_host=False) is None


def test_implicit_push_target_is_resolved(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(GUARD, "_current_branch", lambda repo, cwd: "main")
    for command in ("git push", "git push origin", "git push origin HEAD", "git push -u origin"):
        assert GUARD.violation(command, merge_host=False) is not None, command
        assert GUARD.violation(command, merge_host=True) is None, command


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


def test_cd_changes_the_directory_an_implicit_push_is_judged_in(monkeypatch: pytest.MonkeyPatch) -> None:
    """`cd /elsewhere && git push` is judged in /elsewhere; an unknown target makes the branch unknown."""

    def branch_in(repo: str | None, cwd: str | None) -> str | None:
        if cwd == GUARD.UNKNOWN_DIR:
            return None
        return "main" if cwd == "/elsewhere" else "feature/x"

    monkeypatch.setattr(GUARD, "_current_branch", branch_in)
    assert GUARD.violation("cd /elsewhere && git push", merge_host=False) is not None
    assert GUARD.violation("cd - && git push", merge_host=False) is not None
    assert GUARD.violation("cd $HOME && git push", merge_host=False) is not None
    assert GUARD.violation("cd /elsewhere && git push origin feature/x", merge_host=False) is None
    assert GUARD.violation("git push", merge_host=False) is None
