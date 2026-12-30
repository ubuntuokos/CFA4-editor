"""Export (G2-16 section 5): CSV (RFC 4180, UTF-8) and PDF (``QPdfWriter``, as the G2-13 documents). The file goes where the user says,
is written whole or not at all, and the export is audited without its content."""

from __future__ import annotations

import csv
import io
import os
import tempfile
from collections.abc import Mapping
from pathlib import Path
from typing import Any

from sqlalchemy import Engine

from ..db.uow import Actor, os_actor, uow
from ..errors import InvalidInput, TimeExportFailed
from . import core, report, timesheets

_keep: list[Any] = []  # the headless application object lives as long as the process
_COLUMNS = ("production", "task", "person", "category", "date", "minutes", "kind", "timesheet_status")
_FORMULA_START = ("=", "+", "-", "@", "\t", "\r")


def _cell(value: Any) -> str:
    """One CSV cell; a text that a spreadsheet would run as a formula gets a leading apostrophe."""
    text = "" if value is None else str(value)
    return "'" + text if text.startswith(_FORMULA_START) else text


def csv_text(rows: list[dict[str, Any]]) -> str:
    buf = io.StringIO(newline="")
    writer = csv.writer(buf, lineterminator="\r\n", quoting=csv.QUOTE_MINIMAL)
    writer.writerow(_COLUMNS)
    for r in rows:
        writer.writerow([_cell(r["production"]), _cell(r["task"]), _cell(r["person"]), _cell(r["category"]), r["work_date"].isoformat(),
                         int(r["minutes"]), r["kind"], r["status"]])  # fmt: skip
    return buf.getvalue()


def _pdf_lines(engine: Engine, params: Mapping[str, Any], actor: Actor) -> list[str]:
    lines: list[str] = []
    if params.get("timesheet_id") is not None:
        sheet = timesheets.get(engine, {"id": params["timesheet_id"]}, actor)
        lines += [f"Timesheet {sheet['week_start']} ({sheet['status']})", ""]
        lines += [f"{e['work_date']}  {e['minutes']:>5} min  {e['kind']}" + (f"  {e['note']}" if e.get("note") else "") for e in sheet["entries"]]
        lines += ["", f"Week total: {sheet['week_minutes']} min"]
        return lines
    rep = report.report(engine, params, actor)
    lines += ["Time report " + f"{params.get('date_from')} - {params.get('date_to')}", ""]
    for r in rep["rows"]:
        label = ", ".join(str(v) for k, v in r["group"].items() if k.endswith("_label") or k in ("week", "month")) or "all"
        lines.append(f"{label}: {r['logged_minutes']} min ({r['entries']} entries)")
    lines += ["", f"Total: {rep['totals']['logged_minutes']} min"]
    return lines


def _write_pdf(path: Path, lines: list[str]) -> None:
    from PySide6.QtCore import QMarginsF
    from PySide6.QtGui import QFont, QGuiApplication, QPageLayout, QPageSize, QPainter, QPdfWriter

    if QGuiApplication.instance() is None:  # fonts need an application object; a headless one is enough for a file
        os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
        _keep.append(QGuiApplication([]))
    writer = QPdfWriter(str(path))
    writer.setPageSize(QPageSize(QPageSize.PageSizeId.A4))
    writer.setPageMargins(QMarginsF(15, 15, 15, 15), QPageLayout.Unit.Millimeter)
    painter = QPainter(writer)
    try:
        painter.setFont(QFont("DejaVu Sans Mono", 9))
        step = painter.fontMetrics().lineSpacing()
        y, page_h = step, writer.height()
        for line in lines:
            if y > page_h - step:
                writer.newPage()
                y = step
            painter.drawText(0, y, line)
            y += step
    finally:
        painter.end()


def export(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.time.export``: ``format`` ``csv`` (the entries behind the filter) or ``pdf`` (a timesheet with ``timesheet_id``, else the
    report), to the absolute ``path``. Only what the actor may see is written."""
    actor = actor or os_actor()
    fmt, raw = params.get("format"), params.get("path")
    if fmt not in ("csv", "pdf"):
        raise InvalidInput("format is csv or pdf")
    if not isinstance(raw, str) or not raw or "\x00" in raw or not os.path.isabs(raw):
        raise InvalidInput("path must be an absolute file path")
    target = Path(raw)
    tmp_name = ""
    try:
        if fmt == "csv":
            with engine.connect() as conn:
                rows = report.entry_rows(conn, actor, params)
            payload, count = csv_text(rows).encode("utf-8"), len(rows)
        else:
            lines = _pdf_lines(engine, params, actor)
            payload, count = b"", len(lines)
        fd, tmp_name = tempfile.mkstemp(prefix=".time-export-", dir=str(target.parent))
        os.close(fd)
        if fmt == "csv":
            Path(tmp_name).write_bytes(payload)
        else:
            _write_pdf(Path(tmp_name), lines)
        os.replace(tmp_name, target)
        tmp_name = ""
    except (OSError, ImportError, RuntimeError) as exc:
        raise TimeExportFailed(f"{type(exc).__name__}: {exc}"[:200]) from exc
    finally:
        if tmp_name:
            Path(tmp_name).unlink(missing_ok=True)  # a half-written file never stays
    with uow(engine, actor) as u:
        u.audit("time.exported", "time_export", core.person_of(u.conn, actor), production_id=params.get("production_id"),
                change={"format": fmt, "rows": count}, command_id="backlot.time.export")  # fmt: skip
    return {"path": str(target), "format": fmt, "rows": count}
