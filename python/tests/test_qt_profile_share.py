"""Sequence profiles, P3 (CFA4-SEQUENCE-PROFILES-001): the Import… / Export… buttons and the status
line after an import. Reads the panel's source, so it needs no Qt (the dialog's own tests are in
``test_qt_sequence_profiles.py``)."""

from __future__ import annotations

import ast
from pathlib import Path
from typing import Any

SOURCE = Path(__file__).resolve().parents[1] / "cfa4_qt" / "panels" / "sequence_profiles.py"


def _import_summary() -> Any:
    tree = ast.parse(SOURCE.read_text(encoding="utf-8"))
    node = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "import_summary")
    namespace: dict[str, Any] = {"Any": Any, "fmt": lambda text, **values: text.format(**values)}
    exec(compile(ast.Module([node], []), str(SOURCE), "exec"), namespace)  # noqa: S102
    return namespace["import_summary"]


def test_the_status_line_counts_what_the_engine_reported() -> None:
    summary = _import_summary()
    r: dict[str, Any] = {"imported": ["A", "B"], "skipped": ["C"], "failed": [{"error": "x"}], "profiles": {}}
    assert summary(r) == "Imported 2, skipped 1 (already there), refused 1"


def test_the_status_line_survives_odd_replies() -> None:
    summary = _import_summary()
    odd: list[Any] = [None, 5, "x", [], {}, {"imported": "no", "skipped": None, "failed": {"a": 1}}]
    for r in odd:
        assert summary(r) == "Imported 0, skipped 0 (already there), refused 0"


def test_the_dialog_has_import_and_export_buttons_over_the_engine_commands() -> None:
    text = SOURCE.read_text(encoding="utf-8")
    for needle in (
        '("import", tr("Import…"), self.import_profiles)',
        '("export", tr("Export…"), self.export_profiles)',
        '"sequenceProfiles.import",\n            {"path": path, "onConflict": "skip"}',
        '"sequenceProfiles.export",\n            {"path": path, "overwrite": True}',
    ):
        assert needle in text, needle
