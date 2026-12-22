"""Settings ▸ System ▸ **Accounts and tokens** (CFA4-ACCOUNT-001 §6, D-SB4, D-5).

A metadata-only Qt6 view over the engine's ``account.*`` IPC methods:
``account.status``, ``account.list``, ``account.audit`` and ``account.lock``.

**Strict D-SB4 security invariant:**
The Qt6 GUI NEVER receives, stores or displays raw secret values (tokens or passphrases).
All parsers strictly whitelist non-secret metadata fields and discard any unexpected keys.
When the Secret Broker is unavailable, the page reports ``no_secret_store`` with no fallback
secret store (D-5).

Object names:
``settings.accounts``, ``settings.accounts.intro``, ``settings.accounts.statusBox``,
``settings.accounts.stateBanner``, ``settings.accounts.stateValue``,
``settings.accounts.backendValue``, ``settings.accounts.entryCountValue``,
``settings.accounts.idleLockValue``, ``settings.accounts.hardeningValue``,
``settings.accounts.openSystem``, ``settings.accounts.lock``,
``settings.accounts.refresh``, ``settings.accounts.actionStatus``,
``settings.accounts.itemsTable``, ``settings.accounts.itemsNote``,
``settings.accounts.auditTable``, ``settings.accounts.auditNote``,
``settings.accounts.cliNotice``.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QAbstractItemView,
    QGridLayout,
    QGroupBox,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from .. import theme
from ..i18n import N_, fmt, tr

ACCOUNTS_PAGE = "accounts"
ACCOUNTS_TITLE = N_("Accounts and tokens")
AUDIT_LIMIT = 100

Label = Callable[..., QLabel]


def _opt_str(value: Any) -> str:
    return value if isinstance(value, str) else ""


def _opt_int(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) else None


@dataclass(frozen=True)
class AccountStatus:
    """Parsed ``account.status`` metadata (0 secret values)."""

    available: bool
    code: str
    unlocked: bool
    locked: bool
    vault_exists: bool
    entry_count: int | None
    idle_lock_secs: int | None
    backend: str
    role: str
    hardening_available: bool
    error: str = ""

    @staticmethod
    def parse(raw: Any) -> AccountStatus:
        """Parse an ``account.status`` reply defensively; never raises."""
        if not isinstance(raw, dict):
            return AccountStatus(
                available=False,
                code="no_secret_store",
                unlocked=False,
                locked=True,
                vault_exists=False,
                entry_count=None,
                idle_lock_secs=None,
                backend="cfa4-secret-broker",
                role="",
                hardening_available=False,
                error="invalid status reply",
            )
        available = raw.get("available") is True
        code = _opt_str(raw.get("code")) or ("ok" if available else "no_secret_store")
        unlocked = available and raw.get("unlocked") is True
        locked = (not unlocked) if raw.get("locked") is None else (raw.get("locked") is True)
        return AccountStatus(
            available=available,
            code=code,
            unlocked=unlocked,
            locked=locked,
            vault_exists=raw.get("vaultExists") is True,
            entry_count=_opt_int(raw.get("entryCount")),
            idle_lock_secs=_opt_int(raw.get("idleLockSecs")),
            backend=_opt_str(raw.get("backend")) or "cfa4-secret-broker",
            role=_opt_str(raw.get("role")),
            hardening_available=raw.get("hardeningAvailable") is True,
            error=_opt_str(raw.get("error")),
        )


@dataclass(frozen=True)
class AccountItem:
    """Whitelisted non-secret metadata row from ``account.list``."""

    id: str
    provider: str
    label: str
    version: int | None
    scopes: tuple[str, ...]
    created_at: str
    updated_at: str
    expires_at: str

    @staticmethod
    def parse_list(raw: Any) -> tuple[str, list[AccountItem], str]:
        """Return ``(code, items, error)`` from an ``account.list`` reply."""
        if not isinstance(raw, dict):
            return ("no_secret_store", [], "invalid list reply")
        code = _opt_str(raw.get("code")) or ("ok" if raw.get("available") is True else "no_secret_store")
        error = _opt_str(raw.get("error"))
        raw_items = raw.get("items")
        items: list[AccountItem] = []
        if isinstance(raw_items, list):
            for entry in raw_items:
                if not isinstance(entry, dict):
                    continue
                raw_scopes = entry.get("scopes")
                scopes = tuple(s for s in raw_scopes if isinstance(s, str)) if isinstance(raw_scopes, list) else ()
                items.append(
                    AccountItem(
                        id=_opt_str(entry.get("id")),
                        provider=_opt_str(entry.get("provider")),
                        label=_opt_str(entry.get("label")),
                        version=_opt_int(entry.get("version")),
                        scopes=scopes,
                        created_at=_opt_str(entry.get("createdAt")),
                        updated_at=_opt_str(entry.get("updatedAt")),
                        expires_at=_opt_str(entry.get("expiresAt")),
                    )
                )
        return (code, items, error)


@dataclass(frozen=True)
class AuditEntry:
    """Whitelisted value-less audit record from ``account.audit``."""

    timestamp: str
    op: str
    key: str
    caller_pid: int | None
    caller_uid: int | None
    caller_exe_sha256: str
    outcome: str
    detail: str

    @staticmethod
    def parse_list(raw: Any) -> tuple[str, list[AuditEntry], str]:
        """Return ``(code, entries, error)`` from an ``account.audit`` reply."""
        if not isinstance(raw, dict):
            return ("no_secret_store", [], "invalid audit reply")
        code = _opt_str(raw.get("code")) or ("ok" if raw.get("available") is True else "no_secret_store")
        error = _opt_str(raw.get("error"))
        raw_entries = raw.get("entries")
        entries: list[AuditEntry] = []
        if isinstance(raw_entries, list):
            for entry in raw_entries:
                if not isinstance(entry, dict):
                    continue
                entries.append(
                    AuditEntry(
                        timestamp=_opt_str(entry.get("timestamp")),
                        op=_opt_str(entry.get("op")),
                        key=_opt_str(entry.get("key")),
                        caller_pid=_opt_int(entry.get("callerPid")),
                        caller_uid=_opt_int(entry.get("callerUid")),
                        caller_exe_sha256=_opt_str(entry.get("callerExeSha256")),
                        outcome=_opt_str(entry.get("outcome")),
                        detail=_opt_str(entry.get("detail")),
                    )
                )
        return (code, entries, error)


def _setup_table(table: QTableWidget) -> None:
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
    table.verticalHeader().setVisible(False)
    table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
    table.horizontalHeader().setStretchLastSection(True)
    table.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)


def _fit_table(table: QTableWidget) -> None:
    height = table.horizontalHeader().height() + 4 + sum(table.rowHeight(r) for r in range(table.rowCount()))
    table.setFixedHeight(max(height, 44))


def status_banner_text(status: AccountStatus) -> str:
    """Human-readable status banner for the broker/vault state."""
    if not status.available and status.code == "no_secret_store":
        return tr("Secret Broker unavailable (no_secret_store). No fallback secret store is used.")
    if not status.available:
        detail = status.error or status.code
        return fmt("Secret Broker error: {detail}", detail=detail)
    if status.locked or not status.unlocked:
        return tr("Secret Broker is running, but the vault is locked. Unlock it with cfa4-secret-broker.")
    return tr("Secret Broker is running and the vault is unlocked.")


def accounts_page(
    parent: QWidget,
    label: Label,
    engine: Any,
    open_system: Callable[[], None] | None = None,
) -> QWidget:
    """Build the Settings ▸ System ▸ Accounts and tokens page."""
    box = QWidget(parent)
    box.setObjectName("settings.accounts")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.setSpacing(12)

    col.addWidget(
        label(
            box,
            tr("Metadata-only view of the local Secret Broker. Raw tokens and passphrases never enter the Qt6 GUI or engine IPC."),
            "settings.accounts.intro",
            dim=True,
        )
    )

    # ----- Broker and vault status card -----
    status_box = QGroupBox(tr("Secret Broker and vault"), box)
    status_box.setObjectName("settings.accounts.statusBox")
    status_col = QVBoxLayout(status_box)
    status_col.setSpacing(8)

    banner = label(box, tr("Loading…"), "settings.accounts.stateBanner", bold=True)
    status_col.addWidget(banner)

    grid = QGridLayout()
    grid.setHorizontalSpacing(14)
    grid.setVerticalSpacing(4)
    grid.setColumnStretch(1, 1)

    state_val = label(status_box, "—", "settings.accounts.stateValue")
    backend_val = label(status_box, "cfa4-secret-broker", "settings.accounts.backendValue")
    entry_count_val = label(status_box, "—", "settings.accounts.entryCountValue")
    idle_lock_val = label(status_box, "—", "settings.accounts.idleLockValue")
    hardening_val = label(status_box, "—", "settings.accounts.hardeningValue")

    rows_meta = [
        (tr("Status"), state_val),
        (tr("Backend"), backend_val),
        (tr("Stored entries"), entry_count_val),
        (tr("Idle auto-lock"), idle_lock_val),
        (tr("Root hardening (secret-vault)"), hardening_val),
    ]
    for r, (caption, widget) in enumerate(rows_meta):
        grid.addWidget(label(status_box, caption, dim=True), r, 0)
        grid.addWidget(widget, r, 1)
    status_col.addLayout(grid)

    actions = QHBoxLayout()
    lock_btn = QPushButton(tr("Lock vault"), status_box)
    lock_btn.setObjectName("settings.accounts.lock")
    lock_btn.setAutoDefault(False)
    lock_btn.setEnabled(False)
    refresh_btn = QPushButton(tr("Refresh"), status_box)
    refresh_btn.setObjectName("settings.accounts.refresh")
    refresh_btn.setAutoDefault(False)
    actions.addWidget(lock_btn)
    actions.addWidget(refresh_btn)
    if open_system is not None:
        sys_btn = QPushButton(tr("System Settings (root)"), status_box)
        sys_btn.setObjectName("settings.accounts.openSystem")
        sys_btn.setAutoDefault(False)
        sys_btn.clicked.connect(lambda _c=False: open_system())
        actions.addWidget(sys_btn)
    actions.addStretch(1)
    status_col.addLayout(actions)

    action_status = label(status_box, "", "settings.accounts.actionStatus", dim=True)
    status_col.addWidget(action_status)
    col.addWidget(status_box)

    # ----- Stored account metadata table -----
    col.addWidget(label(box, tr("Stored account metadata"), bold=True))
    items_table = QTableWidget(0, 7, box)
    items_table.setObjectName("settings.accounts.itemsTable")
    items_table.setHorizontalHeaderLabels([
        tr("Account ID"),
        tr("Provider"),
        tr("Label"),
        tr("Version"),
        tr("Scopes"),
        tr("Updated"),
        tr("Expires"),
    ])
    _setup_table(items_table)
    _fit_table(items_table)
    col.addWidget(items_table)
    items_note = label(box, tr("Loading…"), "settings.accounts.itemsNote", dim=True)
    col.addWidget(items_note)

    # ----- Audit log table -----
    col.addWidget(label(box, tr("Audit log"), bold=True))
    audit_table = QTableWidget(0, 6, box)
    audit_table.setObjectName("settings.accounts.auditTable")
    audit_table.setHorizontalHeaderLabels([
        tr("Timestamp"),
        tr("Operation"),
        tr("Key"),
        tr("Caller PID"),
        tr("Outcome"),
        tr("Detail"),
    ])
    _setup_table(audit_table)
    _fit_table(audit_table)
    col.addWidget(audit_table)
    audit_note = label(box, tr("Loading…"), "settings.accounts.auditNote", dim=True)
    col.addWidget(audit_note)

    # ----- Direct secret management notice (D-SB3 / D-SB4) -----
    col.addWidget(label(box, tr("Direct secret management"), bold=True))
    cli_notice = label(
        box,
        tr("Adding, rotating or deleting tokens happens directly through the cfa4-secret-broker CLI with broker-side approval (polkit or vault passphrase), so raw secrets never pass through the Qt6 GUI or engine IPC."),
        "settings.accounts.cliNotice",
        dim=True,
    )
    col.addWidget(cli_notice)

    col.addStretch(1)

    state: dict[str, Any] = {"busy": False}

    def apply_status(st: AccountStatus) -> None:
        banner.setText(status_banner_text(st))
        if not st.available:
            state_val.setText(tr("Unavailable"))
            banner.setStyleSheet(f"font-weight: bold; color: {theme.current().danger};")
        elif st.locked or not st.unlocked:
            state_val.setText(tr("Locked"))
            banner.setStyleSheet(f"font-weight: bold; color: {theme.current().danger};")
        else:
            state_val.setText(tr("Unlocked"))
            banner.setStyleSheet(f"font-weight: bold; color: {theme.current().text};")
        backend_val.setText(st.backend)
        entry_count_val.setText(str(st.entry_count) if st.entry_count is not None else "—")
        idle_lock_val.setText(fmt("{seconds} s", seconds=st.idle_lock_secs) if st.idle_lock_secs is not None else "—")
        hardening_val.setText(tr("Installed") if st.hardening_available else tr("Not installed"))
        lock_btn.setEnabled(st.available and st.unlocked and not state["busy"])

    def apply_items(code: str, items: list[AccountItem], error: str) -> None:
        items_table.setRowCount(len(items))
        for r, item in enumerate(items):
            cells = (
                item.id,
                item.provider or "—",
                item.label or "—",
                str(item.version) if item.version is not None else "—",
                ", ".join(item.scopes) if item.scopes else "—",
                item.updated_at or "—",
                item.expires_at or "—",
            )
            for c, text in enumerate(cells):
                items_table.setItem(r, c, QTableWidgetItem(text))
        _fit_table(items_table)
        if items:
            items_note.setText("")
        elif code == "vault_locked":
            items_note.setText(tr("Unlock the vault to list stored account metadata."))
        elif code == "no_secret_store":
            items_note.setText(tr("Secret Broker unavailable (no_secret_store). No fallback secret store is used."))
        elif code != "ok" and error:
            items_note.setText(fmt("Secret Broker error: {detail}", detail=error))
        else:
            items_note.setText(tr("No stored account metadata."))

    def apply_audit(code: str, entries: list[AuditEntry], error: str) -> None:
        audit_table.setRowCount(len(entries))
        for r, entry in enumerate(entries):
            cells = (
                entry.timestamp or "—",
                entry.op or "—",
                entry.key or "—",
                str(entry.caller_pid) if entry.caller_pid is not None else "—",
                entry.outcome or "—",
                entry.detail or "—",
            )
            for c, text in enumerate(cells):
                audit_table.setItem(r, c, QTableWidgetItem(text))
        _fit_table(audit_table)
        if entries:
            audit_note.setText("")
        elif code == "no_secret_store":
            audit_note.setText(tr("Secret Broker unavailable (no_secret_store). No fallback secret store is used."))
        elif code != "ok" and error:
            audit_note.setText(fmt("Secret Broker error: {detail}", detail=error))
        else:
            audit_note.setText(tr("No audit events recorded."))

    def refresh() -> None:
        def on_status(reply: Any, _bin: Any = None) -> None:
            apply_status(AccountStatus.parse(reply))

        def on_status_err(msg: str) -> None:
            apply_status(
                AccountStatus(
                    available=False,
                    code="ipc_error",
                    unlocked=False,
                    locked=True,
                    vault_exists=False,
                    entry_count=None,
                    idle_lock_secs=None,
                    backend="cfa4-secret-broker",
                    role="",
                    hardening_available=False,
                    error=msg,
                )
            )

        def on_list(reply: Any, _bin: Any = None) -> None:
            apply_items(*AccountItem.parse_list(reply))

        def on_list_err(msg: str) -> None:
            apply_items("ipc_error", [], msg)

        def on_audit(reply: Any, _bin: Any = None) -> None:
            apply_audit(*AuditEntry.parse_list(reply))

        def on_audit_err(msg: str) -> None:
            apply_audit("ipc_error", [], msg)

        engine.call("account.status", {}, on_reply=on_status, on_error=on_status_err)
        engine.call("account.list", {}, on_reply=on_list, on_error=on_list_err)
        engine.call("account.audit", {"limit": AUDIT_LIMIT}, on_reply=on_audit, on_error=on_audit_err)

    def lock_vault() -> None:
        if state["busy"]:
            return
        state["busy"] = True
        lock_btn.setEnabled(False)
        action_status.setText(tr("Locking vault…"))

        def on_locked(reply: Any, _bin: Any = None) -> None:
            state["busy"] = False
            if isinstance(reply, dict) and reply.get("available") is True and reply.get("code") == "ok":
                action_status.setText(tr("Vault locked."))
            elif isinstance(reply, dict) and reply.get("code") == "no_secret_store":
                action_status.setText(tr("Secret Broker unavailable (no_secret_store). No fallback secret store is used."))
            else:
                err = _opt_str(reply.get("error")) if isinstance(reply, dict) else "lock failed"
                action_status.setText(fmt("Secret Broker error: {detail}", detail=err or "lock failed"))
            refresh()

        def on_lock_err(msg: str) -> None:
            state["busy"] = False
            action_status.setText(fmt("Secret Broker error: {detail}", detail=msg))
            refresh()

        engine.call("account.lock", {}, on_reply=on_locked, on_error=on_lock_err)

    lock_btn.clicked.connect(lambda _c=False: lock_vault())
    refresh_btn.clicked.connect(lambda _c=False: refresh())
    refresh()
    return box
