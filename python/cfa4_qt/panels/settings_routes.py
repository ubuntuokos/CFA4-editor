"""Settings ▸ Hardware & Devices ▸ Routes: which backend and device runs each job, and why the others
were left out (CFA4-ACCEL-G5-REMAINING-001, R1/a). Read-only; the data is ``perf.stats``' ``route``."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QAbstractItemView,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from ..route_report import Chain, Routes

ROUTES_PAGE = "routes"
ROUTES_TITLE = N_("Routes")

Label = Callable[..., QLabel]


def _describe(chain: Chain) -> tuple[str, str, str]:
    """The three cells of a job: where it runs, what comes next, what was left out and why."""
    first = chain.runs_on
    if first is None:
        runs = tr("nothing available")
    else:
        runs = f"{first.backend} @ {first.device}"
        if first.experimental:
            runs += f" ({tr('experimental')})"
        if chain.cpu_only:
            runs += f" · {tr('CPU only')}"
    then = " → ".join(
        f"{r.backend} @ {r.device}" + (f" ({tr('experimental')})" if r.experimental else "") for r in chain.fallback
    )
    left_out = "\n".join(f"{p.backend}: {p.text()}" for p in chain.passed)
    return runs, then, left_out


def routes_page(parent: QWidget, label: Label, engine: Any) -> QWidget:
    box = QWidget(parent)
    box.setObjectName("settings.routes")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.addWidget(
        label(
            box,
            tr(
                "Which backend and device runs each job, in the order CFA4 tries them, and why the others were left out. Read-only. Every job also runs on the CPU when no accelerator can take it."
            ),
            "settings.routes.intro",
            dim=True,
        )
    )
    table = QTableWidget(0, 4, box)
    table.setObjectName("settings.routes.table")
    table.setHorizontalHeaderLabels([tr("Job"), tr("Runs on"), tr("Then (fallback)"), tr("Left out")])
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
    table.verticalHeader().setVisible(False)
    table.horizontalHeader().setStretchLastSection(False)
    table.setWordWrap(True)
    table.setTextElideMode(Qt.TextElideMode.ElideNone)
    table.horizontalHeader().sectionResized.connect(lambda *_a: table.resizeRowsToContents())
    col.addWidget(table)
    status = label(box, tr("Reading the routes…"), "settings.routes.status", dim=True)
    refresh = QPushButton(tr("Detect Again"), box)
    refresh.setObjectName("settings.routes.refresh")
    refresh.setAutoDefault(False)
    row = QHBoxLayout()
    row.addWidget(refresh)
    row.addStretch(1)
    col.addLayout(row)
    col.addWidget(status)

    def show(routes: Routes) -> None:
        table.setRowCount(len(routes.chains))
        for i, chain in enumerate(routes.chains):
            runs, then, left_out = _describe(chain)
            for j, text in enumerate((chain.title, runs, then, left_out)):
                item = QTableWidgetItem(text)
                item.setToolTip(text)
                table.setItem(i, j, item)
        table.resizeColumnsToContents()
        table.setColumnWidth(3, max(table.columnWidth(3), 380))  # a reason is a sentence; a long one scrolls
        table.resizeRowsToContents()
        status.setText(
            ""
            if routes.chains
            else tr("No routing decision has been made yet. Open or export a project, then detect again.")
        )

    def failed(message: Any) -> None:
        try:
            status.setText(fmt("Could not read the routes: {error}", error=str(message) or tr("no answer")))
        except RuntimeError:
            pass  # the page was rebuilt meanwhile

    def loaded(result: Any, _b: Any = None) -> None:
        try:
            show(Routes.parse(result))
        except RuntimeError:
            pass  # the page was rebuilt meanwhile

    def ask() -> None:
        status.setText(tr("Reading the routes…"))
        if engine is None:
            failed("")
            return
        engine.call("perf.stats", {}, on_reply=loaded, on_error=failed)

    refresh.clicked.connect(lambda _c=False: ask())
    ask()
    return box
