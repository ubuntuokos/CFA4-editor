"""Settings ▸ System ▸ Accounts and tokens (CFA4-ACCOUNT-001 §6, D-SB4, D-5). Offscreen."""

from __future__ import annotations

import os
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt import i18n  # noqa: E402
from cfa4_qt.panels.settings import MENU, PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_accounts import (  # noqa: E402
    ACCOUNTS_PAGE,
    AccountItem,
    AccountStatus,
    AuditEntry,
    status_banner_text,
)
from cfa4_qt.panels.settings_hardware import QT_ONLY_PAGES, arrange  # noqa: E402
from test_qt_settings_hardware import SCHEMA, StubEngine  # noqa: E402

SECRET_CANARY = "cfa4-qt-canary-raw-token-never-display-994411"


class AccountEngine(StubEngine):
    """Stub engine serving deterministic account.* metadata replies."""

    def __init__(
        self,
        status_reply: dict[str, Any],
        list_reply: dict[str, Any],
        audit_reply: dict[str, Any],
        lock_reply: dict[str, Any] | None = None,
    ) -> None:
        super().__init__()
        self.status_reply = status_reply
        self.list_reply = list_reply
        self.audit_reply = audit_reply
        self.lock_reply = lock_reply or {"available": True, "code": "ok", "locked": True}
        self.on_lock_called: Any = None

    def execute(
        self,
        command: str,
        params: dict[str, Any] | None = None,
        on_reply: Any = None,
        on_error: Any = None,
    ) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, params or {}))
            on_reply(
                {
                    "groups": [*SCHEMA["groups"], {"id": "system", "title": "System"}],
                    "categories": SCHEMA["categories"],
                },
                None,
            )
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)

    def call(
        self,
        method: str,
        params: dict[str, Any] | None = None,
        on_reply: Any = None,
        on_error: Any = None,
    ) -> int:
        if method == "account.status" and on_reply:
            self.sent.append((method, params or {}))
            on_reply(self.status_reply, None)
            return len(self.sent)
        if method == "account.list" and on_reply:
            self.sent.append((method, params or {}))
            on_reply(self.list_reply, None)
            return len(self.sent)
        if method == "account.audit" and on_reply:
            self.sent.append((method, params or {}))
            on_reply(self.audit_reply, None)
            return len(self.sent)
        if method == "account.lock" and on_reply:
            self.sent.append((method, params or {}))
            if self.on_lock_called is not None:
                self.on_lock_called()
            on_reply(self.lock_reply, None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    QtWidgets.QApplication.sendPostedEvents(None, 52)
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def all_rendered_text(root: Any) -> str:
    """Collect all visible text from labels, buttons and table cells under ``root``."""
    parts: list[str] = []
    for lbl in root.findChildren(QtWidgets.QLabel):
        parts.append(lbl.text())
    for btn in root.findChildren(QtWidgets.QPushButton):
        parts.append(btn.text())
    for tbl in root.findChildren(QtWidgets.QTableWidget):
        for r in range(tbl.rowCount()):
            for c in range(tbl.columnCount()):
                it = tbl.item(r, c)
                if it is not None:
                    parts.append(it.text())
    return "\n".join(parts)


def test_no_secret_store_d5_state_is_displayed_without_fallback(app: Any) -> None:
    eng = AccountEngine(
        status_reply={
            "available": False,
            "code": "no_secret_store",
            "unlocked": False,
            "locked": True,
            "vaultExists": False,
            "entryCount": None,
            "idleLockSecs": None,
            "backend": "cfa4-secret-broker",
            "role": None,
            "hardeningAvailable": False,
            "error": "socket missing",
        },
        list_reply={"available": False, "code": "no_secret_store", "items": [], "error": "socket missing"},
        audit_reply={"available": False, "code": "no_secret_store", "entries": [], "error": "socket missing"},
    )
    d = PreferencesDialog(None, eng, ACCOUNTS_PAGE)
    assert ("account.status", {}) in eng.sent
    assert ("account.list", {}) in eng.sent
    assert ("account.audit", {"limit": 100}) in eng.sent
    assert "no_secret_store" in find(d, QtWidgets.QLabel, "settings.accounts.stateBanner").text()
    assert find(d, QtWidgets.QLabel, "settings.accounts.stateValue").text() == "Unavailable"
    assert find(d, QtWidgets.QLabel, "settings.accounts.hardeningValue").text() == "Not installed"
    assert not find(d, QtWidgets.QPushButton, "settings.accounts.lock").isEnabled()
    assert find(d, QtWidgets.QTableWidget, "settings.accounts.itemsTable").rowCount() == 0
    assert find(d, QtWidgets.QTableWidget, "settings.accounts.auditTable").rowCount() == 0
    assert "no_secret_store" in find(d, QtWidgets.QLabel, "settings.accounts.itemsNote").text()
    assert not d.reset_button.isEnabled()
    d.close()


def test_unlocked_broker_renders_metadata_and_never_displays_raw_secrets(app: Any) -> None:
    eng = AccountEngine(
        status_reply={
            "available": True,
            "code": "ok",
            "unlocked": True,
            "locked": False,
            "vaultExists": True,
            "entryCount": 1,
            "idleLockSecs": 300,
            "backend": "cfa4-secret-broker",
            "role": "metadata",
            "hardeningAvailable": True,
            "secret": SECRET_CANARY,
        },
        list_reply={
            "available": True,
            "code": "ok",
            "items": [
                {
                    "id": "hf/main",
                    "provider": "huggingface",
                    "label": "HF Read Token",
                    "version": 2,
                    "scopes": ["read:models", "read:datasets"],
                    "createdAt": "2026-12-22T07:00:00Z",
                    "updatedAt": "2026-12-22T07:30:00Z",
                    "expiresAt": "2027-01-01T00:00:00Z",
                    "value": SECRET_CANARY,
                    "token": SECRET_CANARY,
                    "passphrase": SECRET_CANARY,
                }
            ],
        },
        audit_reply={
            "available": True,
            "code": "ok",
            "entries": [
                {
                    "timestamp": "2026-12-22T07:31:00Z",
                    "op": "lease",
                    "key": "hf/main",
                    "callerPid": 4242,
                    "callerUid": 1000,
                    "callerExeSha256": "abc123",
                    "outcome": "ok",
                    "detail": "memfd leased",
                    "rawSecret": SECRET_CANARY,
                }
            ],
        },
    )
    d = PreferencesDialog(None, eng, ACCOUNTS_PAGE)
    assert find(d, QtWidgets.QLabel, "settings.accounts.stateValue").text() == "Unlocked"
    assert find(d, QtWidgets.QLabel, "settings.accounts.entryCountValue").text() == "1"
    assert find(d, QtWidgets.QLabel, "settings.accounts.idleLockValue").text() == "300 s"
    assert find(d, QtWidgets.QLabel, "settings.accounts.hardeningValue").text() == "Installed"
    assert find(d, QtWidgets.QPushButton, "settings.accounts.lock").isEnabled()
    items_table = find(d, QtWidgets.QTableWidget, "settings.accounts.itemsTable")
    assert items_table.rowCount() == 1
    assert items_table.item(0, 0).text() == "hf/main"
    assert items_table.item(0, 1).text() == "huggingface"
    assert items_table.item(0, 2).text() == "HF Read Token"
    assert items_table.item(0, 3).text() == "2"
    assert items_table.item(0, 4).text() == "read:models, read:datasets"
    audit_table = find(d, QtWidgets.QTableWidget, "settings.accounts.auditTable")
    assert audit_table.rowCount() == 1
    assert audit_table.item(0, 1).text() == "lease"
    assert audit_table.item(0, 3).text() == "4242"
    assert audit_table.item(0, 4).text() == "ok"
    # D-SB4 strict invariant: raw secret canary NEVER appears anywhere in the Qt6 UI
    assert SECRET_CANARY not in all_rendered_text(d)
    assert "cfa4-secret-broker" in find(d, QtWidgets.QLabel, "settings.accounts.cliNotice").text()
    # Open System Settings (root) button navigates to systemComponents
    find(d, QtWidgets.QPushButton, "settings.accounts.openSystem").click()
    assert d.page == "systemComponents"
    d.close()


def test_lock_button_calls_account_lock_and_refreshes_to_locked_state(app: Any) -> None:
    eng = AccountEngine(
        status_reply={
            "available": True,
            "code": "ok",
            "unlocked": True,
            "locked": False,
            "vaultExists": True,
            "entryCount": 2,
            "idleLockSecs": 600,
            "backend": "cfa4-secret-broker",
            "role": "metadata",
            "hardeningAvailable": False,
        },
        list_reply={"available": True, "code": "ok", "items": [{"id": "yt/prod", "provider": "youtube", "label": "YT", "version": 1, "scopes": [], "createdAt": "", "updatedAt": "", "expiresAt": ""}]},
        audit_reply={"available": True, "code": "ok", "entries": []},
    )

    def flip_to_locked() -> None:
        eng.status_reply = {**eng.status_reply, "unlocked": False, "locked": True}
        eng.list_reply = {"available": True, "code": "vault_locked", "items": [], "error": "vault is locked"}

    eng.on_lock_called = flip_to_locked
    d = PreferencesDialog(None, eng, ACCOUNTS_PAGE)
    lock_btn = find(d, QtWidgets.QPushButton, "settings.accounts.lock")
    assert lock_btn.isEnabled()
    lock_btn.click()
    assert ("account.lock", {}) in eng.sent
    assert find(d, QtWidgets.QLabel, "settings.accounts.actionStatus").text() == "Vault locked."
    assert find(d, QtWidgets.QLabel, "settings.accounts.stateValue").text() == "Locked"
    assert not lock_btn.isEnabled()
    assert find(d, QtWidgets.QTableWidget, "settings.accounts.itemsTable").rowCount() == 0
    assert "Unlock the vault" in find(d, QtWidgets.QLabel, "settings.accounts.itemsNote").text()
    d.close()


def test_vault_locked_state_is_handled_clearly(app: Any) -> None:
    eng = AccountEngine(
        status_reply={
            "available": True,
            "code": "ok",
            "unlocked": False,
            "locked": True,
            "vaultExists": True,
            "entryCount": 3,
            "idleLockSecs": 300,
            "backend": "cfa4-secret-broker",
            "role": "metadata",
            "hardeningAvailable": False,
        },
        list_reply={"available": True, "code": "vault_locked", "items": [], "error": "vault locked"},
        audit_reply={
            "available": True,
            "code": "ok",
            "entries": [{"timestamp": "2026-12-22T08:00:00Z", "op": "lock", "key": "", "callerPid": 111, "outcome": "ok", "detail": "manual"}],
        },
    )
    d = PreferencesDialog(None, eng, ACCOUNTS_PAGE)
    assert find(d, QtWidgets.QLabel, "settings.accounts.stateValue").text() == "Locked"
    assert "locked" in find(d, QtWidgets.QLabel, "settings.accounts.stateBanner").text().lower()
    assert not find(d, QtWidgets.QPushButton, "settings.accounts.lock").isEnabled()
    assert "Unlock the vault" in find(d, QtWidgets.QLabel, "settings.accounts.itemsNote").text()
    assert find(d, QtWidgets.QTableWidget, "settings.accounts.auditTable").rowCount() == 1
    d.close()


def test_accounts_page_wiring_and_en_hu_i18n(app: Any) -> None:
    assert ACCOUNTS_PAGE in QT_ONLY_PAGES
    assert (ACCOUNTS_PAGE, "Accounts and tokens…") in MENU
    schema = {"groups": [*SCHEMA["groups"], {"id": "system", "title": "System"}], "categories": SCHEMA["categories"]}
    groups = {g["id"]: [c["id"] for c in pages] for g, pages in arrange(schema) if g is not None}
    assert ACCOUNTS_PAGE in groups["system"]

    # Verify every key in CFA4-SECRET-BROKER.keys is translated in hu.tsv
    root = Path(__file__).resolve().parents[2]
    keys_file = root / "i18n" / "required" / "CFA4-SECRET-BROKER.keys"
    keys = [line for line in keys_file.read_text(encoding="utf-8").splitlines() if line.strip() and not line.startswith("#")]
    assert len(keys) >= 30
    hu_catalog = i18n.parse_catalog((root / "i18n" / "hu.tsv").read_text(encoding="utf-8"))[0]
    for key in keys:
        assert key in hu_catalog and hu_catalog[key] != key, f"hu.tsv missing/untranslated: {key!r}"

    # Render in Hungarian and restore English
    prev = i18n.TR
    try:
        i18n.TR = i18n.Translator("hu")
        st = AccountStatus.parse({
            "available": False,
            "code": "no_secret_store",
            "unlocked": False,
            "locked": True,
            "vaultExists": False,
            "backend": "cfa4-secret-broker",
            "hardeningAvailable": False,
        })
        assert "Tartalék kulcstár nincs használatban" in status_banner_text(st)
    finally:
        i18n.TR = prev


def test_defensive_parsers_handle_malformed_and_hostile_replies() -> None:
    st = AccountStatus.parse(None)
    assert not st.available and st.code == "no_secret_store" and st.locked
    code, items, _err = AccountItem.parse_list(None)
    assert code == "no_secret_store" and items == []
    code, items, _err = AccountItem.parse_list(
        {"available": True, "code": "ok", "items": [123, {"id": "k1", "version": True, "scopes": ["a", 7], "secret": SECRET_CANARY}]}
    )
    assert code == "ok" and len(items) == 1
    assert items[0].id == "k1" and items[0].version is None and items[0].scopes == ("a",)
    assert SECRET_CANARY not in repr(items[0])
    code, entries, _err = AuditEntry.parse_list(None)
    assert code == "no_secret_store" and entries == []
