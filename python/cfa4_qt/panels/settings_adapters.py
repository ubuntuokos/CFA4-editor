"""Settings ▸ **Adapters** (CFA4-ADAPTER-REGISTRY-001 §6.3, AR-5).

The table of the Adapter Registry: what each render and media adapter is, its state, licence and
reason. The page asks only the engine (``adapter.list|enable|disable|health_check``) and makes no
network call; the engine is the only authority on what is allowed. ``Enable`` stays inactive while
the licence is not compatible or the state does not permit it.

Object names: ``settings.adapters``, ``.table``, ``.enable``, ``.disable``, ``.health``,
``.reason``, ``.error``, ``.refresh``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QAbstractItemView, QHBoxLayout, QHeaderView, QLabel, QPushButton, QTableWidget, QTableWidgetItem, QVBoxLayout, QWidget

from ..design import scale
from ..i18n import N_, tr

ADAPTERS_PAGE = "adapters"
ADAPTERS_TITLE = N_("Adapters")

COLUMNS = (N_("Adapter"), N_("Identifier"), N_("Kind"), N_("Version"), N_("Adapter state"), N_("License status"), N_("Adapter reason"), N_("Route backend"))
STATES = {
    "Declared": N_("Declared"), "Validated": N_("Validated"), "LicenseChecked": N_("License checked"), "Installed": N_("Installed"),
    "HealthChecked": N_("Health checked"), "Enabled": N_("Enabled"), "Disabled": N_("Disabled"), "Deprecated": N_("Deprecated"),
    "Removed": N_("Removed"), "BlockedByLicense": N_("Blocked by license"), "BlockedByPlatform": N_("Blocked by platform"),
    "BlockedByDependency": N_("Blocked by dependency"), "Unhealthy": N_("Unhealthy"), "AwaitingApproval": N_("Awaiting approval"),
}
LICENSES = {"compatible": N_("Compatible"), "pending_review": N_("Pending review"), "incompatible": N_("Incompatible")}
NOT_COMPATIBLE = N_("The adapter cannot be enabled because its license is not compatible.")
PENDING = N_("The adapter license is pending review and cannot be enabled.")
SENTENCES = {
    "ADAPTER_LICENSE_BLOCKED": NOT_COMPATIBLE,
    "ADAPTER_PROTOCOL_UNSUPPORTED": N_("The worker protocol version is not supported."),
    "ADAPTER_HANDSHAKE_MISMATCH": N_("The worker handshake did not match the registry descriptor."),
    "ADAPTER_CANCELLED": N_("Adapter health check was cancelled."),
}
# the backends with a switch behind them (Preferences ▸ Media Backends)
SWITCHABLE = ("ffmpeg", "gstreamer")


def sentence(message: str) -> str:
    """The translated sentence for the ``ADAPTER_*`` code that starts ``message``, else the message."""
    for code, text in SENTENCES.items():
        if code in message:
            return tr(text)
    return message


def reason_text(row: dict[str, Any]) -> str:
    if row.get("gpl3Compat") == "pending_review":
        return tr(PENDING)
    if row.get("gpl3Compat") == "incompatible":
        return tr(NOT_COMPATIBLE)
    code = str(row.get("reasonCode") or "")
    if code in ("", "ADAPTER_OK"):
        return ""
    detail = str(row.get("reasonDetail") or "")[:300]
    return f"{code}: {sentence(code) if code in SENTENCES else detail}".rstrip(": ")


def cells(row: dict[str, Any]) -> list[str]:
    state = str(row.get("state") or "")
    compat = str(row.get("gpl3Compat") or "")
    licence = str(row.get("licenseSpdx") or "")
    return [
        tr(str(row.get("displayName") or "")),
        str(row.get("adapterId") or ""),
        str(row.get("kind") or ""),
        str(row.get("version") or ""),
        tr(STATES[state]) if state in STATES else state,
        f"{licence} ({tr(LICENSES[compat])})" if compat in LICENSES else licence,
        reason_text(row),
        str(row.get("routeBackendId") or ""),
    ]


def adapters_page(parent: QWidget, label: Callable[..., QLabel], engine: Any = None) -> QWidget:
    box = QWidget(parent)
    box.setObjectName("settings.adapters")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.setSpacing(scale.px(10))

    table = QTableWidget(0, len(COLUMNS), box)
    table.setObjectName("settings.adapters.table")
    table.setHorizontalHeaderLabels([tr(c) for c in COLUMNS])
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
    table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
    table.verticalHeader().setVisible(False)
    table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
    table.setMinimumHeight(scale.px(260))
    col.addWidget(table, 1)

    buttons = QHBoxLayout()
    made: dict[str, QPushButton] = {}
    for name, text in (("enable", N_("Enable adapter")), ("disable", N_("Disable adapter")), ("health", N_("Check adapter health")), ("refresh", N_("Refresh"))):
        button = QPushButton(tr(text), box)
        button.setObjectName(f"settings.adapters.{name}")
        button.setEnabled(False)
        buttons.addWidget(button)
        made[name] = button
    buttons.addStretch(1)
    col.addLayout(buttons)

    reason = label(box, "", "settings.adapters.reason")
    reason.setWordWrap(True)
    col.addWidget(reason)
    error = label(box, "", "settings.adapters.error", dim=True)
    error.setWordWrap(True)
    error.setVisible(False)
    col.addWidget(error)
    note = label(box, tr("Built-in adapters keep working without the database."), "settings.adapters.note", dim=True)
    note.setWordWrap(True)
    col.addWidget(note)
    if engine is not None:
        _wire(engine, table, made, reason, error)
    return box


def _wire(engine: Any, table: QTableWidget, buttons: dict[str, QPushButton], reason: QLabel, error: QLabel) -> None:
    rows: list[dict[str, Any]] = []

    def selected() -> dict[str, Any] | None:
        picked = table.selectionModel().selectedRows()
        index = picked[0].row() if picked else -1
        return rows[index] if 0 <= index < len(rows) else None

    def select() -> None:
        row = selected()
        state = str(row.get("state")) if row else ""
        compatible = bool(row) and (row or {}).get("gpl3Compat") == "compatible"
        buttons["enable"].setEnabled(compatible and state in ("Disabled", "HealthChecked"))
        buttons["disable"].setEnabled(bool(row) and (row or {}).get("routeBackendId") in SWITCHABLE and state != "Disabled")
        buttons["health"].setEnabled(bool(row))
        reason.setText(reason_text(row) if row else "")

    def paint(reply: Any) -> None:
        keep = (selected() or {}).get("adapterId")
        data = reply.get("adapters") if isinstance(reply, dict) else None
        rows[:] = [r for r in data if isinstance(r, dict)] if isinstance(data, list) else []
        table.blockSignals(True)
        table.clearSelection()
        table.setRowCount(len(rows))
        for i, row in enumerate(rows):
            for j, text in enumerate(cells(row)):
                item = QTableWidgetItem(text)
                item.setToolTip(text)
                item.setTextAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
                table.setItem(i, j, item)
        table.blockSignals(False)
        for i, row in enumerate(rows):
            if row.get("adapterId") == keep:
                table.selectRow(i)
        select()

    def show(message: Any) -> None:
        error.setText(sentence(str(message)[:400]))
        error.setVisible(True)

    def refresh() -> None:
        engine.execute("adapter.list", {}, on_reply=lambda r, _b=None: paint(r), on_error=show)

    def failed(message: Any) -> None:
        show(message)
        refresh()

    def act(command: str) -> None:
        row = selected()
        if row is None:
            return
        error.setVisible(False)
        engine.execute(command, {"adapterId": str(row.get("adapterId"))}, on_reply=lambda _r, _b=None: refresh(), on_error=failed)

    table.itemSelectionChanged.connect(select)
    buttons["enable"].clicked.connect(lambda _c=False: act("adapter.enable"))
    buttons["disable"].clicked.connect(lambda _c=False: act("adapter.disable"))
    buttons["health"].clicked.connect(lambda _c=False: act("adapter.health_check"))
    def reload(_checked: bool = False) -> None:
        error.setVisible(False)
        refresh()

    buttons["refresh"].clicked.connect(reload)
    buttons["refresh"].setEnabled(True)
    refresh()
