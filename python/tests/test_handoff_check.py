"""CFA4-DEV-AI-ORCHESTRATION-001 F6 (GAP-C4): the hand-over block check, without network access."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location("handoff_check", ROOT / "scripts" / "dev" / "handoff_check.py")
assert _spec is not None and _spec.loader is not None
HC = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = HC
_spec.loader.exec_module(HC)

BLOCK = """Átadási blokk:
- Feladat: CFA4-DEV-AI-ORCHESTRATION-001 F6
- Állapot: a tesztek zöldek, ág claude/x, utolsó commit abc1234
- Utolsó kapu: pytest 159 passed (napló: PR-megjegyzés)
- Nyitott blokkolók: nincs
- SPEC-hivatkozások: nincs
- Következő lépés: a CodeRabbit-kör után átadni a gazdának
"""
HANDOVER = "Átadva: session_a → session_b, tulajdonosi jóváhagyással, 2026-12-29\n"


def test_not_a_handover_passes() -> None:
    assert HC.check("Munkamenet: x\n\nsemmi átadás") == []


def test_complete_block_passes() -> None:
    assert HC.check(HANDOVER + "\n" + BLOCK) == []


def test_missing_block_fails() -> None:
    assert HC.check(HANDOVER) == ["Az `Átadva:` sor mellett hiányzik az `Átadási blokk:`."]


def test_missing_field_is_named() -> None:
    body = HANDOVER + BLOCK.replace("- Nyitott blokkolók: nincs\n", "")
    assert HC.check(body) == ["Hiányzó mező: Nyitott blokkolók."]


@pytest.mark.parametrize("value", ["", "<mi kész>", "…", "-", "TODO"])
def test_empty_or_placeholder_field_fails(value: str) -> None:
    body = HANDOVER + BLOCK.replace("a CodeRabbit-kör után átadni a gazdának", value)
    assert HC.check(body) == ["Üres vagy kitöltetlen mező: Következő lépés."]


def test_block_may_follow_other_text(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    path = tmp_path / "body.md"
    path.write_text(
        "Munkamenet: x\n" + HANDOVER + "\nszöveg\n\n" + BLOCK + "\nCodeRabbit: nem kell\n", encoding="utf-8"
    )
    assert HC.main(["--body-file", str(path)]) == 0
    assert "PASS" in capsys.readouterr().out


def test_incomplete_exit_one(tmp_path: Path) -> None:
    path = tmp_path / "body.md"
    path.write_text(HANDOVER, encoding="utf-8")
    assert HC.main(["--body-file", str(path)]) == 1


def test_unreadable_pr_exit_two(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    def boom(repo: str, number: int) -> str:
        raise RuntimeError("no network")

    monkeypatch.setattr(HC, "pr_body", boom)
    assert HC.main(["--pr", "1"]) == 2
    assert "nem sikerült" in capsys.readouterr().err
