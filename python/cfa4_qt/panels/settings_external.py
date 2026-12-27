"""System ▸ **External Sources** (CFA4-VIDEO-EXTERNAL-SOURCES-001 F3.5, PR-E).

Provides the Qt6 Settings page for the external sources kill switches, per-provider toggles, and
the local external request log:

* All three switch levels (``external.network.enabled``, ``external.download.enabled``,
  ``external.providers.<id>.enabled``) are ``human_only`` (ADR 0017 / DP-14) and are changed
  exclusively through ``engine.human_execute("prefs.set", ...)``.
* ``external.download.enabled`` is only enabled while ``external.network.enabled`` is checked.
* ``external.log`` (DP-15) and ``external.log.clear`` (PR-E) are ``human_only`` commands and are
  invoked exclusively through ``engine.human_execute(...)``.

Object names: ``settings.external``, ``settings.external.scope``, ``settings.external.fetch``,
``settings.external.network``, ``settings.external.download``, ``settings.external.providers``,
``settings.external.providers.empty``, ``settings.external.provider.<id>``,
``settings.external.log.table``, ``settings.external.log.empty``,
``settings.external.log.refresh``, ``settings.external.log.clear``, ``settings.external.error``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QAbstractItemView,
    QCheckBox,
    QFrame,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QMessageBox,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from .. import theme
from ..i18n import N_, fmt, tr

EXTERNAL_PAGE = "externalSources"
EXTERNAL_TITLE = N_("External Sources")
LOG_LIMIT = 100


def _format_bytes_or_error(entry: dict[str, Any]) -> str:
    err = entry.get("error")
    if isinstance(err, str) and err.strip():
        return err.strip()
    parts: list[str] = []
    status = entry.get("status")
    if isinstance(status, int):
        parts.append(str(status))
    nbytes = entry.get("bytes")
    if isinstance(nbytes, int):
        parts.append(f"{nbytes} B")
    return " · ".join(parts) if parts else "—"


def external_page(parent: QWidget, label: Callable[..., QLabel], engine: Any = None) -> QWidget:
    box = QWidget(parent)
    box.setObjectName("settings.external")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.setSpacing(10)

    # ADR 0017 §7 protection-scope notice
    scope_frame = QFrame(box)
    scope_frame.setFrameShape(QFrame.Shape.StyledPanel)
    scope_frame.setStyleSheet(f"border: 1px solid {theme.current().text_dim};")
    sl = QVBoxLayout(scope_frame)
    scope = label(
        scope_frame,
        tr("Protection scope: blocks agent and control-channel calls, not another process running as the same OS user."),
        "settings.external.scope",
        dim=True,
    )
    scope.setWordWrap(True)
    sl.addWidget(scope)
    col.addWidget(scope_frame)

    fetch_status = label(box, tr("Fetch helper: status unavailable"), "settings.external.fetch", dim=True)
    fetch_status.setWordWrap(True)
    col.addWidget(fetch_status)

    # Switch group 1 & 2: network & download
    col.addWidget(label(box, tr("External Switches"), bold=True))
    network_cb = QCheckBox(tr("Allow external network access"), box)
    network_cb.setObjectName("settings.external.network")
    network_cb.setChecked(False)
    col.addWidget(network_cb)

    download_cb = QCheckBox(tr("Allow external downloads"), box)
    download_cb.setObjectName("settings.external.download")
    download_cb.setChecked(False)
    download_cb.setEnabled(False)
    col.addWidget(download_cb)

    dl_note = label(box, tr("Downloads require external network access to be enabled."), dim=True)
    dl_note.setWordWrap(True)
    col.addWidget(dl_note)

    # Switch group 3: per-provider switches
    col.addWidget(label(box, tr("External Providers"), bold=True))
    providers_box = QWidget(box)
    providers_box.setObjectName("settings.external.providers")
    providers_layout = QVBoxLayout(providers_box)
    providers_layout.setContentsMargins(0, 0, 0, 0)
    providers_layout.setSpacing(4)
    providers_empty = label(providers_box, tr("No external providers are configured."), "settings.external.providers.empty", dim=True)
    providers_layout.addWidget(providers_empty)
    col.addWidget(providers_box)

    # Error / feedback label
    error_label = label(box, "", "settings.external.error", dim=True)
    error_label.setWordWrap(True)
    error_label.setVisible(False)
    col.addWidget(error_label)

    # Request log section
    col.addWidget(label(box, tr("External Request Log"), bold=True))
    btn_row = QHBoxLayout()
    btn_row.setContentsMargins(0, 0, 0, 0)
    btn_row.setSpacing(8)
    refresh_btn = QPushButton(tr("Refresh Log"), box)
    refresh_btn.setObjectName("settings.external.log.refresh")
    clear_btn = QPushButton(tr("Clear Log"), box)
    clear_btn.setObjectName("settings.external.log.clear")
    btn_row.addWidget(refresh_btn)
    btn_row.addWidget(clear_btn)
    btn_row.addStretch(1)
    col.addLayout(btn_row)

    log_empty = label(box, tr("No external requests logged."), "settings.external.log.empty", dim=True)
    col.addWidget(log_empty)

    table = QTableWidget(0, 5, box)
    table.setObjectName("settings.external.log.table")
    table.setHorizontalHeaderLabels([
        tr("Time (UTC)"),
        tr("Provider"),
        tr("Target / URL"),
        tr("Decision"),
        tr("Bytes / Error"),
    ])
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
    table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
    table.verticalHeader().setVisible(False)
    header = table.horizontalHeader()
    header.setSectionResizeMode(0, QHeaderView.ResizeMode.ResizeToContents)
    header.setSectionResizeMode(1, QHeaderView.ResizeMode.ResizeToContents)
    header.setSectionResizeMode(2, QHeaderView.ResizeMode.Stretch)
    header.setSectionResizeMode(3, QHeaderView.ResizeMode.ResizeToContents)
    header.setSectionResizeMode(4, QHeaderView.ResizeMode.ResizeToContents)
    table.setMinimumHeight(160)
    table.setVisible(False)
    col.addWidget(table)

    col.addStretch(1)

    if engine is not None:
        _wire(
            box,
            engine,
            fetch_status,
            network_cb,
            download_cb,
            providers_box,
            providers_layout,
            providers_empty,
            error_label,
            log_empty,
            table,
            refresh_btn,
            clear_btn,
        )
    return box


def _wire(
    box: QWidget,
    engine: Any,
    fetch_status: QLabel,
    network_cb: QCheckBox,
    download_cb: QCheckBox,
    providers_box: QWidget,
    providers_layout: QVBoxLayout,
    providers_empty: QLabel,
    error_label: QLabel,
    log_empty: QLabel,
    table: QTableWidget,
    refresh_btn: QPushButton,
    clear_btn: QPushButton,
) -> None:
    provider_checks: dict[str, QCheckBox] = {}
    syncing = {"busy": False}

    def show_error(msg: str) -> None:
        try:
            error_label.setText(msg)
            error_label.setVisible(bool(msg))
        except RuntimeError:
            pass

    def set_switch(key: str, value: bool, on_done: Callable[[], None] | None = None) -> None:
        human_exec = getattr(engine, "human_execute", None)
        if not callable(human_exec):
            show_error("human_execute is unavailable")
            return

        def ok(_reply: Any, _body: Any = None) -> None:
            show_error("")
            if on_done is not None:
                on_done()
            load_status()

        def fail(msg: Any) -> None:
            show_error(str(msg))
            load_status()

        human_exec("prefs.set", {"key": key, "value": bool(value)}, on_reply=ok, on_error=fail)

    def sync_providers(providers: dict[str, Any]) -> None:
        sorted_ids = sorted(str(k) for k in providers)
        for old_id in list(provider_checks):
            if old_id not in providers:
                cb = provider_checks.pop(old_id)
                providers_layout.removeWidget(cb)
                cb.deleteLater()
        providers_empty.setVisible(not sorted_ids)
        for pid in sorted_ids:
            enabled = bool(providers.get(pid))
            box_cb = provider_checks.get(pid)
            if box_cb is None:
                box_cb = QCheckBox(pid, providers_box)
                box_cb.setObjectName(f"settings.external.provider.{pid}")
                box_cb.toggled.connect(lambda checked, p=pid: _on_provider_toggled(p, checked))
                providers_layout.addWidget(box_cb)
                provider_checks[pid] = box_cb
            box_cb.blockSignals(True)
            box_cb.setChecked(enabled)
            box_cb.blockSignals(False)

    def _on_provider_toggled(pid: str, checked: bool) -> None:
        if syncing["busy"]:
            return
        set_switch(f"external.providers.{pid}.enabled", checked)

    def _on_network_toggled(checked: bool) -> None:
        if syncing["busy"]:
            return
        if not checked:
            download_cb.blockSignals(True)
            download_cb.setChecked(False)
            download_cb.blockSignals(False)
            download_cb.setEnabled(False)
        else:
            download_cb.setEnabled(True)
        set_switch("external.network.enabled", checked)

    def _on_download_toggled(checked: bool) -> None:
        if syncing["busy"]:
            return
        if checked and not network_cb.isChecked():
            download_cb.blockSignals(True)
            download_cb.setChecked(False)
            download_cb.blockSignals(False)
            download_cb.setEnabled(False)
            return
        set_switch("external.download.enabled", checked)

    def apply_status(reply: Any, _body: Any = None) -> None:
        if not isinstance(reply, dict):
            return
        syncing["busy"] = True
        try:
            net_on = bool(reply.get("network", False))
            dl_on = bool(reply.get("download", False)) and net_on
            network_cb.blockSignals(True)
            network_cb.setChecked(net_on)
            network_cb.blockSignals(False)

            download_cb.blockSignals(True)
            download_cb.setChecked(dl_on)
            download_cb.setEnabled(net_on)
            download_cb.blockSignals(False)

            fetch = reply.get("fetch")
            if isinstance(fetch, dict) and fetch.get("available"):
                fetch_status.setText(fmt("Fetch helper: available ({path})", path=str(fetch.get("path") or "")))
            elif isinstance(fetch, dict):
                fetch_status.setText(tr("Fetch helper: not installed"))
            else:
                fetch_status.setText(tr("Fetch helper: status unavailable"))

            providers = reply.get("providers")
            sync_providers(providers if isinstance(providers, dict) else {})
        except RuntimeError:
            pass
        finally:
            syncing["busy"] = False

    def load_status() -> None:
        execute = getattr(engine, "execute", None)
        if not callable(execute):
            return
        execute("external.status", {}, on_reply=apply_status, on_error=lambda m: show_error(str(m)))

    def apply_log(reply: Any, _body: Any = None) -> None:
        entries = reply.get("entries") if isinstance(reply, dict) else None
        rows = [e for e in entries if isinstance(e, dict)] if isinstance(entries, list) else []
        try:
            table.setRowCount(len(rows))
            for idx, entry in enumerate(rows):
                target = str(entry.get("url") or entry.get("host") or "")
                vals = [
                    str(entry.get("ts_utc") or ""),
                    str(entry.get("provider") or ""),
                    target,
                    str(entry.get("decision") or ""),
                    _format_bytes_or_error(entry),
                ]
                for col_idx, val in enumerate(vals):
                    item = QTableWidgetItem(val)
                    item.setFlags(item.flags() & ~Qt.ItemFlag.ItemIsEditable)
                    table.setItem(idx, col_idx, item)
            has_rows = len(rows) > 0
            log_empty.setVisible(not has_rows)
            table.setVisible(has_rows)
        except RuntimeError:
            pass

    def load_log() -> None:
        human_exec = getattr(engine, "human_execute", None)
        if not callable(human_exec):
            return
        human_exec("external.log", {"limit": LOG_LIMIT}, on_reply=apply_log, on_error=lambda m: show_error(str(m)))

    def on_refresh() -> None:
        show_error("")
        load_status()
        load_log()

    def on_clear() -> None:
        answer = QMessageBox.question(
            box,
            tr("Clear External Request Log"),
            tr("Delete the external request log and its rotated copies?"),
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No,
            QMessageBox.StandardButton.No,
        )
        if answer != QMessageBox.StandardButton.Yes:
            return
        human_exec = getattr(engine, "human_execute", None)
        if not callable(human_exec):
            show_error("human_execute is unavailable")
            return

        def cleared(_reply: Any, _body: Any = None) -> None:
            show_error(tr("External request log cleared."))
            load_log()

        human_exec("external.log.clear", {}, on_reply=cleared, on_error=lambda m: show_error(str(m)))

    network_cb.toggled.connect(_on_network_toggled)
    download_cb.toggled.connect(_on_download_toggled)
    refresh_btn.clicked.connect(on_refresh)
    clear_btn.clicked.connect(on_clear)

    load_status()
    load_log()
