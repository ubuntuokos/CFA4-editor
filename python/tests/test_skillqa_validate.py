# SPDX-License-Identifier: GPL-3.0-or-later
"""D2 tests: every rule has a positive and a negative case; hostile front matter never crashes."""
from __future__ import annotations

from pathlib import Path

import pytest

from cfa4_devtools.skillqa import SkillQaError, cli, read_skill
from cfa4_devtools.skillqa.frontmatter import parse
from cfa4_devtools.skillqa.validate import validate

GOOD = "---\nname: demo\ndescription: Use when the user asks for a demo of the validation engine\nlicense: MIT\n---\n# Demo\n\nDo the demo step by step with care.\n"


def make(base: Path, text: str = GOOD, **extra: str) -> Path:
    base.mkdir(parents=True, exist_ok=True)
    (base / "SKILL.md").write_text(text, encoding="utf-8")
    for rel, body in extra.items():
        path = base / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body, encoding="utf-8")
    return base


def ids(path: Path, mode: str = "full") -> dict[str, str]:
    report = validate(read_skill(path), mode)
    return {f["id"]: f["severity"] for f in report["findings"]}


def test_clean_skill_has_no_findings_above_info(tmp_path: Path) -> None:
    found = ids(make(tmp_path / "demo"))
    assert all(sev == "INFO" for sev in found.values()), found


@pytest.mark.parametrize(
    ("text", "rule", "severity"),
    [
        ("# no front matter\n", "FM_MISSING", "HIGH"),
        ("---\nname: demo\ndescription: x y z\n", "FM_UNCLOSED", "HIGH"),
        ("---\nname: a\nname: b\ndescription: d\n---\nbody text here for the skill\n", "FM_DUPLICATE_KEY", "HIGH"),
        ("---\nname: demo\ndescription: d\nmeta:\n\tx: 1\n---\nbody\n", "FM_TAB", "HIGH"),
        ("---\nname: &a demo\ndescription: d\n---\nbody\n", "FM_UNSUPPORTED", "MEDIUM"),
        ("---\nname: demo\ndescription: d\nnested:\n  a: 1\n---\nbody\n", "FM_UNSUPPORTED", "MEDIUM"),
        ("---\nname: demo\ndescription: d\nx: {a: 1}\n---\nbody\n", "FM_UNSUPPORTED", "MEDIUM"),
    ],
)
def test_front_matter_rules(tmp_path: Path, text: str, rule: str, severity: str) -> None:
    assert ids(make(tmp_path / "demo", text))[rule] == severity


def test_front_matter_supported_subset() -> None:
    values, issues, body = parse("---\nname: demo\ndescription: >\n  one\n  two\nallowed-tools:\n  - Read\n  - Grep\nx: [a, b]\n---\nBody\n")
    assert issues == []
    assert values == {"name": "demo", "description": "one two", "allowed-tools": ["Read", "Grep"], "x": ["a", "b"]}
    assert body.strip() == "Body"


def test_front_matter_too_long_is_reported() -> None:
    _, issues, _ = parse("---\n" + "k: v\n" * 500 + "---\n")
    assert any(i.rule == "FM_TOO_LONG" for i in issues)


@pytest.mark.parametrize("garbage", ["---\n:::\n\x00\n---\n", "---\n- a\n- b\n---\n", "---\n\"unterminated: x\n---\n", "---\n---\n", "---"])
def test_front_matter_garbage_never_raises(garbage: str) -> None:
    parse(garbage)


def test_str_rules(tmp_path: Path) -> None:
    skill = make(
        tmp_path / "demo",
        GOOD + "[ok](notes.md) [bad](missing.md) [up](../x.md) [web](https://example.com) [anchor](#top)\n",
        **{"notes.md": "same", "copy.md": "same", "empty.txt": "", "run.sh": "echo hi\n"},
    )
    (skill / "run.sh").chmod(0o755)
    found = ids(skill)
    assert found["STR_BROKEN_LINK"] == "MEDIUM"
    assert found["STR_LINK_ESCAPES_ROOT"] == "HIGH"
    assert found["STR_DUPLICATE_FILE"] == "LOW"
    assert found["STR_EMPTY_FILE"] == "LOW"
    assert found["STR_EXECUTABLE_FILE"] == "MEDIUM"
    assert list(ids(make(tmp_path / "clean")).keys()).count("STR_BROKEN_LINK") == 0


def test_str_skill_md_empty_and_plugin_manifest(tmp_path: Path) -> None:
    assert ids(make(tmp_path / "e", ""))["STR_SKILL_MD_EMPTY"] == "HIGH"
    assert ids(make(tmp_path / "p", **{".claude-plugin/plugin.json": "{}"}))["STR_PLUGIN_MANIFEST"] == "MEDIUM"


def test_meta_rules(tmp_path: Path) -> None:
    found = ids(make(tmp_path / "other", "---\nname: Bad_Name\ndescription: short\n---\nbody text of the skill is here\n"))
    assert found["META_NAME_INVALID"] == "MEDIUM"
    assert found["META_NAME_DIR_MISMATCH"] == "LOW"
    assert found["META_DESCRIPTION_TOO_SHORT"] == "LOW"
    assert found["META_LICENSE_MISSING"] == "LOW"
    none = ids(make(tmp_path / "n", "---\nlicense: MIT\n---\nbody text of the skill is here\n"))
    assert none["META_NAME_MISSING"] == "HIGH" and none["META_DESCRIPTION_MISSING"] == "HIGH"
    long = ids(make(tmp_path / "demo2", f"---\nname: demo2\ndescription: {'x' * 1100}\nlicense: MIT\n---\nbody text of the skill is here\n"))
    assert long["META_DESCRIPTION_TOO_LONG"] == "LOW"
    assert "META_NAME_INVALID" not in ids(make(tmp_path / "demo"))


def test_tech_rules_are_heuristic_and_never_above_medium(tmp_path: Path) -> None:
    text = "---\nname: demo\ndescription: Does things\nlicense: MIT\n---\n" + ("This long repeated line is here to be repeated." + "\n") * 3 + "TODO: later\n"
    found = ids(make(tmp_path / "demo", text))
    assert found["TECH_NO_TRIGGER"] == "LOW"
    assert found["TECH_REDUNDANT_LINES"] == "LOW"
    assert found["TECH_TODO_MARKER"] == "LOW"
    empty = ids(make(tmp_path / "e2", "---\nname: e2\ndescription: Use when empty\nlicense: MIT\n---\n"))
    assert empty["TECH_BODY_EMPTY"] == "MEDIUM"
    assert all(sev in ("MEDIUM", "LOW", "INFO") for rule, sev in {**found, **empty}.items() if rule.startswith("TECH"))


def test_compat_rules(tmp_path: Path) -> None:
    text = "---\nname: demo\ndescription: Use when needed for compat checking\nlicense: MIT\nallowed-tools:\n  - WebFetch\n  - Bash(sudo apt install x)\n---\nRun setup.exe now please\n"
    found = ids(make(tmp_path / "demo", text))
    assert found["COMPAT_NETWORK_TOOL"] == "MEDIUM"
    assert found["COMPAT_FORBIDDEN_TOOL"] == "HIGH"
    assert found["COMPAT_PLATFORM"] == "MEDIUM"
    assert not [r for r in ids(make(tmp_path / "ok")) if r.startswith("COMPAT")]


def test_harness_rules(tmp_path: Path) -> None:
    report = validate(read_skill(make(tmp_path / "demo", "# no front matter\n")), "full")
    by_harness = {h["harness"]: h["status"] for h in report["harness"]}
    assert set(by_harness.values()) == {"not_loaded"}
    sev = {f["id"]: f["severity"] for f in report["findings"] if f["id"] == "HAR_NOT_LOADED"}
    assert sev == {"HAR_NOT_LOADED": "HIGH"} or "HIGH" in {f["severity"] for f in report["findings"] if f["id"] == "HAR_NOT_LOADED"}
    ok = validate(read_skill(make(tmp_path / "ok")), "full")
    assert {h["status"] for h in ok["harness"]} == {"loadable"}


def test_modes(tmp_path: Path) -> None:
    skill = make(tmp_path / "demo", "---\nname: demo\ndescription: Does things\nlicense: MIT\nallowed-tools: WebFetch\n---\nbody text of the skill is here\n")
    quick = ids(skill, "quick")
    assert not [r for r in quick if r.startswith(("TECH", "COMPAT", "HAR"))]
    compat = ids(skill, "compat")
    assert set(r.split("_")[0] for r in compat) <= {"COMPAT", "HAR"} and "COMPAT_NETWORK_TOOL" in compat
    assert validate(read_skill(skill), "revalidate")["compared_to"] is None
    with pytest.raises(SkillQaError):
        validate(read_skill(skill), "security")
    with pytest.raises(SkillQaError):
        validate(read_skill(skill), "bogus")


def test_cli_validate_by_path_and_by_id_offline(tmp_path: Path) -> None:
    skill = make(tmp_path / "demo")
    reg = str(tmp_path / "reg")
    first = cli.run(["validate", str(skill), "--registry", reg, "--json"])
    assert first["ok"] and first["data"]["rules_version"] == "1"
    sha = first["data"]["input_sha256"]
    again = cli.run(["validate", sha, "--mode", "quick", "--registry", reg, "--json"])
    assert again["ok"] and again["data"]["mode"] == "quick"
    assert cli.run(["validate", "0" * 64, "--registry", reg, "--json"])["code"] == "SKILL_NOT_FOUND"
    assert cli.run(["validate", "not-a-thing", "--registry", reg, "--json"])["code"] == "SKILL_NOT_FOUND"
    assert cli.run(["validate", str(skill), "--mode", "nope", "--registry", reg, "--json"])["code"] == "SKILLQA_BAD_ARGUMENTS"


def test_cli_validate_by_id_keeps_executable_info(tmp_path: Path) -> None:
    skill = make(tmp_path / "demo", **{"run.sh": "echo hi\n"})
    (skill / "run.sh").chmod(0o755)
    reg = str(tmp_path / "reg")
    sha = cli.run(["validate", str(skill), "--registry", reg, "--json"])["data"]["input_sha256"]
    findings = cli.run(["validate", sha, "--registry", reg, "--json"])["data"]["findings"]
    assert any(f["id"] == "STR_EXECUTABLE_FILE" and f["severity"] == "MEDIUM" for f in findings)
