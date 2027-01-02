"""DCP-34: the parity run script builds its measurement record from an existing run (no engine needed)."""

import subprocess
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "dev" / "dcp-parity-run.sh"


def _assemble(tmp_path: Path, log: str) -> str:
    (tmp_path / "report.md").write_text("# parity\n", encoding="utf-8")
    (tmp_path / "test.log").write_text(log, encoding="utf-8")
    subprocess.run(["bash", str(SCRIPT), "--assemble", str(tmp_path)], check=True, capture_output=True)
    return (tmp_path / "RECORD.md").read_text(encoding="utf-8")


def test_record_has_pins_hashes_and_results(tmp_path: Path) -> None:
    record = _assemble(tmp_path, "running 1 test\ntest native_and_reference_engine_are_compared ... ok\ntest result: ok. 1 passed\n")
    assert "99d0fd863fe05eb806f1625233f2e93676ead268" in record
    assert "1.2026.10.03" in record
    assert "test.log" in record and "report.md" in record
    assert "test result: ok. 1 passed" in record
    assert "WARNING" not in record


def test_record_flags_a_skipped_run(tmp_path: Path) -> None:
    record = _assemble(tmp_path, "dcp_inspect is not installed (x); skipping\ntest result: ok. 1 passed\n")
    assert "not a real parity measurement" in record


def test_assemble_without_report_fails(tmp_path: Path) -> None:
    r = subprocess.run(["bash", str(SCRIPT), "--assemble", str(tmp_path)], capture_output=True)
    assert r.returncode == 2


def test_no_mode_is_a_usage_error() -> None:
    assert subprocess.run(["bash", str(SCRIPT)], capture_output=True).returncode == 2
